### Added
- Server: a playable copy of videos the browser can't play (`/api/files/ID/playable`): repackaged into MP4 when the picture is H.264, VP9 or AV1, converted to H.264 otherwise; one job at a time, at low priority, with time, memory and size limits. The viewers start using it in a later step.
