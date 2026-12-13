# 0077. The new-connection form keeps its size and colours the address

Status: accepted (0.9.7)

Follows 0069 (connection addresses) in spirit: the address has patterns, the user has a field.

## Context

While an address was typed the lines under it changed: the examples that still fitted, then
what was understood or wrong, then the login rows appeared. The window changed height at
every key, and error text came and went.

## Decision

- **A constant height.** The form reserves the room of everything it can show (the eight
  patterns and every login row), whatever is shown (`Form::with_reserve`).
- **All patterns, always**, one per line (`connections::patterns`): `sftp`, `agent`, `scs`,
  `davs`, `dav`, `smb`, `s3`, `rclone:REMOTE:path`. The one that fits what is typed
  (`connections::best_match`: its protocol was typed, else the first that starts with the
  text) is drawn in bold, the others dim.
- **The address changes colour**, no message: red while it is not valid, blue once it is
  (`Control::validity`; empty is not coloured). Enter or Ctrl+T on a wrong address only
  moves the focus to it. The line above the patterns says what was understood once the
  address is valid, and the title of the patterns before that.

## Consequences

The remaining messages (a name that is taken, a missing user) stay under their field and
fit in the reserved extra line.
