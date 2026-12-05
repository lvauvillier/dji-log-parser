//! The commands. Their ids are stable: never renamed, only added.

use std::sync::Arc;

use flight_model::{Channel, Event, EventFilter, EventKind, FlightLog};
use flight_store::{FlightId, FlightQuery, Imported, Pending, Reimport};
use serde_json::{json, Value};

use crate::params::{integer, number, required_number, required_string, string};
use crate::session::work;
use crate::{Call, CommandError, CommandSpec, Effects, ErrorCode, Requires, Run, Session, Work};

const READ: Effects = Effects::IDEMPOTENT;
const PLAYBACK: Effects = Effects::SESSION.union(Effects::IDEMPOTENT);

/// Points returned by `channel_values` when not asked
const DEFAULT_POINTS: u64 = 1000;
const MAX_POINTS: u64 = 20_000;
/// Events returned by `event_list` when not asked
const DEFAULT_EVENTS: u64 = 100;

static COMMANDS: &[CommandSpec] = &[
    CommandSpec {
        id: "flight_open",
        title: "Open a flight log",
        summary: "Imports a log file brought with the call and opens its flight.",
        effects: Effects::SESSION.union(Effects::STORE).union(Effects::NETWORK),
        requires: Requires::Nothing,
        params: || json!({ "type": "object", "properties": {} }),
        run: Run::Later(flight_open),
    },
    CommandSpec {
        id: "flight_list",
        title: "List the flights",
        summary: "The flights of the backend, with their summary.",
        effects: READ,
        requires: Requires::Nothing,
        params: || json!({ "type": "object", "properties": {} }),
        run: Run::Later(flight_list),
    },
    CommandSpec {
        id: "flight_select",
        title: "Open an imported flight",
        summary: "Opens a flight of the backend by its id.",
        effects: Effects::SESSION,
        requires: Requires::Nothing,
        params: || {
            json!({
                "type": "object",
                "properties": { "flight": { "type": "integer", "description": "Id from flight_list" } },
                "required": ["flight"]
            })
        },
        run: Run::Later(flight_select),
    },
    CommandSpec {
        id: "flight_reimport",
        title: "Reimport flights",
        summary: "Imports again the flights waiting for their keys (once a key is set), or those of an older importer.",
        effects: Effects::STORE.union(Effects::NETWORK),
        requires: Requires::Nothing,
        params: || {
            json!({
                "type": "object",
                "properties": {
                    "which": { "type": "string", "enum": ["pending", "outdated"], "default": "pending" }
                }
            })
        },
        run: Run::Later(flight_reimport),
    },
    CommandSpec {
        id: "flight_close",
        title: "Close the flight",
        summary: "Closes the open flight.",
        effects: Effects::SESSION.union(Effects::IDEMPOTENT),
        requires: Requires::Nothing,
        params: || json!({ "type": "object", "properties": {} }),
        run: Run::Now(|session, _| {
            session.close_flight();
            Ok(json!({}))
        }),
    },
    CommandSpec {
        id: "flight_summary",
        title: "Summary of the flight",
        summary: "Totals, maxima, phases and metadata of the open flight.",
        effects: READ.union(Effects::LOG_CONTENT),
        requires: Requires::OpenFlight,
        params: || json!({ "type": "object", "properties": {} }),
        run: Run::Now(flight_summary),
    },
    CommandSpec {
        id: "channel_list",
        title: "List the channels",
        summary: "The channels the open flight has, with their unit.",
        effects: READ,
        requires: Requires::OpenFlight,
        params: || json!({ "type": "object", "properties": {} }),
        run: Run::Now(channel_list),
    },
    CommandSpec {
        id: "channel_values",
        title: "Values of a channel",
        summary: "The values of a sampled channel over a range of time, reduced to a number of points that keeps the minima and maxima.",
        effects: READ,
        requires: Requires::OpenFlight,
        params: || {
            json!({
                "type": "object",
                "properties": {
                    "channel": { "type": "string", "description": "Id from channel_list" },
                    "from": { "type": "number", "description": "Seconds since the start of the log" },
                    "to": { "type": "number", "description": "Seconds since the start of the log" },
                    "max_points": { "type": "integer", "default": DEFAULT_POINTS, "maximum": MAX_POINTS }
                },
                "required": ["channel"]
            })
        },
        run: Run::Now(channel_values),
    },
    CommandSpec {
        id: "telemetry_at",
        title: "Telemetry at a time",
        summary: "The value of every channel at a time, the playhead when not given.",
        effects: READ.union(Effects::LOG_CONTENT),
        requires: Requires::OpenFlight,
        params: || {
            json!({
                "type": "object",
                "properties": { "t": { "type": "number", "description": "Seconds since the start of the log" } }
            })
        },
        run: Run::Now(telemetry_at),
    },
    CommandSpec {
        id: "event_list",
        title: "List the events",
        summary: "Tips, warnings, photos, videos, takeoffs and landings, in a range of time.",
        effects: READ.union(Effects::LOG_CONTENT),
        requires: Requires::OpenFlight,
        params: || {
            json!({
                "type": "object",
                "properties": {
                    "from": { "type": "number" },
                    "to": { "type": "number" },
                    "kind": { "type": "string", "enum": EVENT_KINDS.iter().map(|(id, _)| *id).collect::<Vec<_>>() },
                    "offset": { "type": "integer", "default": 0 },
                    "limit": { "type": "integer", "default": DEFAULT_EVENTS }
                }
            })
        },
        run: Run::Now(event_list),
    },
    CommandSpec {
        id: "playback_seek",
        title: "Seek",
        summary: "Moves the playhead to a time.",
        effects: PLAYBACK,
        requires: Requires::OpenFlight,
        params: || {
            json!({
                "type": "object",
                "properties": { "t": { "type": "number", "description": "Seconds since the start of the log" } },
                "required": ["t"]
            })
        },
        run: Run::Now(|session, call| {
            let t = required_number(&call.params, "t")?;
            Ok(json!({ "t": session.seek(t) }))
        }),
    },
    CommandSpec {
        id: "playback_play",
        title: "Play",
        summary: "Plays the flight from the playhead.",
        effects: PLAYBACK,
        requires: Requires::OpenFlight,
        params: || json!({ "type": "object", "properties": {} }),
        run: Run::Now(|session, _| {
            session.set_playing(true);
            Ok(json!({ "t": session.playhead() }))
        }),
    },
    CommandSpec {
        id: "playback_pause",
        title: "Pause",
        summary: "Stops the playback at the playhead.",
        effects: PLAYBACK,
        requires: Requires::OpenFlight,
        params: || json!({ "type": "object", "properties": {} }),
        run: Run::Now(|session, _| {
            session.set_playing(false);
            Ok(json!({ "t": session.playhead() }))
        }),
    },
    CommandSpec {
        id: "playback_set_speed",
        title: "Playback speed",
        summary: "Sets the speed of the playback, from 0.1 to 10 times real time.",
        effects: PLAYBACK,
        requires: Requires::Nothing,
        params: || {
            json!({
                "type": "object",
                "properties": { "speed": { "type": "number", "minimum": 0.1, "maximum": 10 } },
                "required": ["speed"]
            })
        },
        run: Run::Now(|session, call| {
            let speed = required_number(&call.params, "speed")?;
            Ok(json!({ "speed": session.set_speed(speed) }))
        }),
    },
    CommandSpec {
        id: "playback_step_event",
        title: "Next or previous event",
        summary: "Moves the playhead to the next or previous event, of a kind if given.",
        effects: PLAYBACK,
        requires: Requires::OpenFlight,
        params: || {
            json!({
                "type": "object",
                "properties": {
                    "direction": { "type": "string", "enum": ["next", "previous"] },
                    "kind": { "type": "string", "enum": EVENT_KINDS.iter().map(|(id, _)| *id).collect::<Vec<_>>() }
                },
                "required": ["direction"]
            })
        },
        run: Run::Now(playback_step_event),
    },
    CommandSpec {
        id: "playback_step_flight_mode",
        title: "Next or previous flight mode",
        summary: "Moves the playhead to the next or previous change of flight mode.",
        effects: PLAYBACK,
        requires: Requires::OpenFlight,
        params: || {
            json!({
                "type": "object",
                "properties": {
                    "direction": { "type": "string", "enum": ["next", "previous"] }
                },
                "required": ["direction"]
            })
        },
        run: Run::Now(playback_step_flight_mode),
    },
    CommandSpec {
        id: "selection_set",
        title: "Select a range",
        summary: "Selects a range of time of the flight.",
        effects: PLAYBACK,
        requires: Requires::OpenFlight,
        params: || {
            json!({
                "type": "object",
                "properties": { "from": { "type": "number" }, "to": { "type": "number" } },
                "required": ["from", "to"]
            })
        },
        run: Run::Now(|session, call| {
            let from = required_number(&call.params, "from")?;
            let to = required_number(&call.params, "to")?;
            let range = from.min(to)..from.max(to);
            session.set_selection(Some(range.clone()));
            Ok(json!({ "from": range.start, "to": range.end }))
        }),
    },
    CommandSpec {
        id: "selection_clear",
        title: "Clear the selection",
        summary: "Clears the selected range.",
        effects: PLAYBACK,
        requires: Requires::Nothing,
        params: || json!({ "type": "object", "properties": {} }),
        run: Run::Now(|session, _| {
            session.set_selection(None);
            Ok(json!({}))
        }),
    },
];

/// All the commands
pub fn commands() -> &'static [CommandSpec] {
    COMMANDS
}

/// A command by its id
pub fn command(id: &str) -> Option<&'static CommandSpec> {
    COMMANDS.iter().find(|spec| spec.id == id)
}

const EVENT_KINDS: &[(&str, EventKind)] = &[
    ("tip", EventKind::Tip),
    ("warning", EventKind::Warning),
    ("photo", EventKind::Photo),
    ("video_start", EventKind::VideoStart),
    ("video_stop", EventKind::VideoStop),
    ("takeoff", EventKind::Takeoff),
    ("landing", EventKind::Landing),
    ("low_battery", EventKind::LowBattery),
    ("critical_battery", EventKind::CriticalBattery),
];

fn event_kind(params: &Value) -> Result<Option<EventKind>, CommandError> {
    let Some(kind) = string(params, "kind")? else {
        return Ok(None);
    };
    EVENT_KINDS
        .iter()
        .find(|(id, _)| *id == kind)
        .map(|(_, kind)| Some(*kind))
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::InvalidParams,
                format!("unknown event kind `{kind}`"),
            )
        })
}

fn kind_id(kind: EventKind) -> &'static str {
    EVENT_KINDS
        .iter()
        .find(|(_, k)| *k == kind)
        .map_or("other", |(id, _)| id)
}

fn flight(session: &Session) -> &Arc<FlightLog> {
    session
        .flight()
        .expect("checked by the availability of the command")
}

fn flight_open(session: &Session, call: Call) -> Result<Work, CommandError> {
    let source = call.source.ok_or_else(|| {
        CommandError::new(ErrorCode::InvalidParams, "no file brought with the call")
    })?;
    let name = source.name.clone();
    let backend = session.start_work();
    Ok(work(async move {
        let id = match backend.import(source).await? {
            Imported::Done { flight } | Imported::Duplicate { of: flight } => flight,
            Imported::Pending { reason, .. } => return Err(pending(&reason)),
        };
        let log = backend.flight(id).await?;
        Ok(Box::new(move |session: &mut Session| {
            session.set_flight(id, log);
            Ok(json!({ "flight": id.0, "name": name }))
        }) as crate::Apply)
    }))
}

/// Why a flight waits, and what to do
fn pending(reason: &Pending) -> CommandError {
    match reason {
        Pending::NoKey => CommandError::new(
            ErrorCode::Pending,
            "This log is encrypted, and its keys must be fetched from DJI.",
        )
        .with_fix("Set a DJI API key in the settings."),
        Pending::Keychains(error) => CommandError::new(
            ErrorCode::Pending,
            format!("The keys of this log could not be fetched from DJI: {error}."),
        )
        .with_fix("Check the DJI API key in the settings, and the network."),
    }
}

fn flight_reimport(session: &Session, call: Call) -> Result<Work, CommandError> {
    let which = match string(&call.params, "which")?.unwrap_or("pending") {
        "pending" => Reimport::Pending,
        "outdated" => Reimport::Outdated,
        other => {
            return Err(CommandError::new(
                ErrorCode::InvalidParams,
                format!("`which` must be `pending` or `outdated`, not `{other}`"),
            ))
        }
    };
    let backend = session.start_work();
    Ok(work(async move {
        let imported = backend.reimport(which).await?;
        let (mut done, mut pending) = (Vec::new(), Vec::new());
        for result in imported {
            match result {
                Imported::Done { flight } | Imported::Duplicate { of: flight } => {
                    done.push(flight.0)
                }
                Imported::Pending { flight, reason } => pending.push(json!({
                    "flight": flight.0,
                    "reason": crate::registry::pending(&reason).message,
                })),
            }
        }
        Ok(
            Box::new(move |_: &mut Session| Ok(json!({ "done": done, "pending": pending })))
                as crate::Apply,
        )
    }))
}

fn flight_list(session: &Session, _call: Call) -> Result<Work, CommandError> {
    let backend = session.start_work();
    Ok(work(async move {
        let rows = backend.list(FlightQuery::default()).await?;
        let rows: Vec<Value> = rows
            .into_iter()
            .map(|row| {
                json!({
                    "flight": row.id.0,
                    "name": row.name,
                    "summary": row.summary,
                    "pending": row.pending.map(|p| format!("{p:?}")),
                })
            })
            .collect();
        Ok(Box::new(move |_: &mut Session| Ok(json!({ "flights": rows }))) as crate::Apply)
    }))
}

fn flight_select(session: &Session, call: Call) -> Result<Work, CommandError> {
    let id =
        FlightId(integer(&call.params, "flight")?.ok_or_else(|| {
            CommandError::new(ErrorCode::InvalidParams, "`flight` must be given")
        })?);
    let backend = session.start_work();
    Ok(work(async move {
        let log = backend.flight(id).await?;
        Ok(Box::new(move |session: &mut Session| {
            session.set_flight(id, log);
            Ok(json!({ "flight": id.0 }))
        }) as crate::Apply)
    }))
}

fn flight_summary(session: &mut Session, _call: &Call) -> Result<Value, CommandError> {
    let log = flight(session);
    Ok(json!({
        "flight": session.flight_id().map(|id| id.0),
        "summary": log.summary,
        "meta": log.meta,
        "phases": log.phases.iter().map(|(range, phase)| json!({
            "phase": phase, "from": range.start, "to": range.end
        })).collect::<Vec<_>>(),
    }))
}

fn channel_list(session: &mut Session, _call: &Call) -> Result<Value, CommandError> {
    let log = flight(session);
    let channels: Vec<Value> = log
        .channels()
        .map(|channel| {
            let info = channel.info();
            json!({
                "id": channel.id(),
                "label": channel.label(),
                "kind": info.kind,
                "quantity": info.quantity,
                "unit": info.quantity.unit(),
                "precision": info.precision,
            })
        })
        .collect();
    Ok(json!({ "channels": channels }))
}

/// A channel of the flight by its id
fn find_channel(log: &FlightLog, id: &str) -> Result<Channel, CommandError> {
    log.channels()
        .find(|channel| channel.id() == id)
        .ok_or_else(|| {
            CommandError::new(
                ErrorCode::NotFound,
                format!("the flight has no channel `{id}`"),
            )
            .with_fix("See channel_list for the channels of the flight.")
        })
}

fn channel_values(session: &mut Session, call: &Call) -> Result<Value, CommandError> {
    let log = flight(session);
    let id = required_string(&call.params, "channel")?;
    let channel = find_channel(log, id)?;
    let Some(series) = log.series(channel) else {
        return Err(CommandError::new(
            ErrorCode::InvalidParams,
            format!("`{id}` is a state: see telemetry_at or the summary"),
        ));
    };
    let t = &log.timeline.t;
    let from = number(&call.params, "from")?.unwrap_or(f64::NEG_INFINITY);
    let to = number(&call.params, "to")?.unwrap_or(f64::INFINITY);
    let max_points = integer(&call.params, "max_points")?
        .unwrap_or(DEFAULT_POINTS)
        .clamp(2, MAX_POINTS) as usize;

    let start = t.partition_point(|time| *time < from);
    let end = t.partition_point(|time| *time <= to);
    let frames: Vec<usize> = (start..end).collect();
    let picked = reduce(&frames, max_points, |i| series.get(i));
    Ok(json!({
        "channel": id,
        "unit": channel.info().quantity.unit(),
        "t": picked.iter().map(|i| t[*i]).collect::<Vec<_>>(),
        // NaN, a missing value, is null in JSON
        "values": picked.iter().map(|i| series.get(*i)).collect::<Vec<_>>(),
        "total": frames.len(),
        "returned": picked.len(),
        "reduced": picked.len() < frames.len(),
    }))
}

/// Picks at most `max` frames, keeping the minimum and maximum of each bucket, in time order
fn reduce(frames: &[usize], max: usize, value: impl Fn(usize) -> f64) -> Vec<usize> {
    if frames.len() <= max {
        return frames.to_vec();
    }
    let buckets = (max / 2).max(1);
    let size = frames.len().div_ceil(buckets);
    let mut picked = Vec::with_capacity(buckets * 2);
    for chunk in frames.chunks(size) {
        let by_value = |a: &&usize, b: &&usize| value(**a).total_cmp(&value(**b));
        let values = chunk.iter().filter(|i| !value(**i).is_nan());
        match (values.clone().min_by(by_value), values.max_by(by_value)) {
            (Some(min), Some(max)) => {
                picked.push(*min.min(max));
                if min != max {
                    picked.push(*min.max(max));
                }
            }
            // All missing: keep one, so that lines break there
            _ => picked.push(chunk[0]),
        }
    }
    picked
}

fn telemetry_at(session: &mut Session, call: &Call) -> Result<Value, CommandError> {
    let t = number(&call.params, "t")?.unwrap_or(session.playhead());
    let log = flight(session);
    let values: serde_json::Map<String, Value> = log
        .series
        .keys()
        .map(|channel| (channel.id(), json!(log.value_at(*channel, t))))
        .collect();
    let states: serde_json::Map<String, Value> = log
        .states
        .keys()
        .filter_map(|channel| {
            let state = log.state_at(*channel, t)?;
            Some((channel.id(), json!(state.label)))
        })
        .collect();
    Ok(json!({
        "t": t,
        "date_time": log.timeline.date_time(t),
        "phase": log.phase_at(t),
        "values": values,
        "states": states,
    }))
}

fn event_json(event: &Event) -> Value {
    json!({
        "t": event.t,
        "kind": kind_id(event.kind),
        "severity": event.severity,
        "message": event.message,
    })
}

fn event_list(session: &mut Session, call: &Call) -> Result<Value, CommandError> {
    let log = flight(session);
    let from = number(&call.params, "from")?.unwrap_or(f64::NEG_INFINITY);
    let to = number(&call.params, "to")?.unwrap_or(f64::INFINITY);
    let kind = event_kind(&call.params)?;
    let offset = integer(&call.params, "offset")?.unwrap_or(0) as usize;
    let limit = integer(&call.params, "limit")?.unwrap_or(DEFAULT_EVENTS) as usize;

    let matching: Vec<&Event> = log
        .events
        .iter()
        .filter(|e| (from..=to).contains(&e.t) && kind.is_none_or(|k| e.kind == k))
        .collect();
    let page: Vec<Value> = matching
        .iter()
        .skip(offset)
        .take(limit)
        .map(|e| event_json(e))
        .collect();
    let next = offset + page.len();
    Ok(json!({
        "events": page,
        "total": matching.len(),
        "next_offset": (next < matching.len()).then_some(next),
    }))
}

fn playback_step_event(session: &mut Session, call: &Call) -> Result<Value, CommandError> {
    let filter = event_kind(&call.params)?.map_or(EventFilter::Any, EventFilter::Kind);
    let t = session.playhead();
    let log = Arc::clone(flight(session));
    let event = match required_string(&call.params, "direction")? {
        "next" => log.next_event_after(t, filter),
        "previous" => log.previous_event_before(t, filter),
        other => {
            return Err(CommandError::new(
                ErrorCode::InvalidParams,
                format!("`direction` must be next or previous, not `{other}`"),
            ))
        }
    };
    match event {
        Some(event) => {
            session.seek(event.t);
            Ok(json!({ "t": event.t, "event": event_json(event) }))
        }
        None => Ok(json!({ "t": t, "event": null })),
    }
}

fn playback_step_flight_mode(session: &mut Session, call: &Call) -> Result<Value, CommandError> {
    let t = session.playhead();
    let log = Arc::clone(flight(session));
    let change = match required_string(&call.params, "direction")? {
        "next" => log.next_state_change_after(Channel::FlightMode, t),
        "previous" => log.previous_state_change_before(Channel::FlightMode, t),
        other => {
            return Err(CommandError::new(
                ErrorCode::InvalidParams,
                format!("`direction` must be next or previous, not `{other}`"),
            ))
        }
    };
    match change {
        Some((at, mode)) => {
            session.seek(at);
            Ok(json!({ "t": at, "flight_mode": mode.label }))
        }
        None => Ok(json!({ "t": t, "flight_mode": null })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_and_in_snake_case() {
        let mut ids: Vec<&str> = COMMANDS.iter().map(|c| c.id).collect();
        for id in &ids {
            assert!(
                id.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
                    && id.contains('_'),
                "{id}"
            );
        }
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), COMMANDS.len());
    }

    #[test]
    fn params_are_objects() {
        for spec in COMMANDS {
            assert_eq!((spec.params)()["type"], "object", "{}", spec.id);
        }
    }

    #[test]
    fn reduce_keeps_the_extremes_in_time_order() {
        let values = [0.0, 5.0, 1.0, -3.0, 2.0, 2.0, 9.0, 0.0];
        let frames: Vec<usize> = (0..values.len()).collect();
        let picked = reduce(&frames, 4, |i| values[i]);
        // Two buckets: the maximum and the minimum of each, in time order
        assert_eq!(picked, [1, 3, 6, 7]);
        assert_eq!(reduce(&frames, 100, |i| values[i]), frames);
    }
}
