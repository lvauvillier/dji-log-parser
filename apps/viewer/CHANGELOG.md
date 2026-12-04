# Changelog

All notable changes to the viewer are documented in this file. The viewer has its own versions and `viewer-v*` tags.

## Unreleased

- Skeleton: theme, icons and base widgets, panels as tiles, timeline, opening a log by file picker or drag and drop, on the desktop and the web
- DJI API key in the settings, kept in the system keychain on the desktop (else `DJI_API_KEY`) and in the browser's local storage on the web; an encrypted log opened without a key opens the settings, and opens itself once the key is saved
