# 0069. One queue for every file operation

- Status: Accepted
- Date: 2026-12-03

## Context

The queue (ADR 0005) knew copy, move and delete. Around it, other places
did the same work by themselves: the window packed and unpacked in its own
task, deleting to the trash ran outside the queue, a second `JobKind` lived
in the scripting host, the host dropped the script's conflict policy when a
queue was there, and a script that waited for a job got a made-up report
("all done") instead of the real one. Pack and unpack did not show in the
jobs window and could not be paused or cancelled there.

Daniele decided (2026-12-03): the queue takes copy, move, delete, pack and
unpack (checksums, hash comparison, synchronization and the picture scan stay
outside: they are not file operations of that kind); scripts get one generic
`job(kind, args)` operation; a script's conflict policy may only be more
cautious than the user's setting; the trash goes through the queue, and
a few items start at once.

## Decision

- **One `JobKind`**, in `pnxr-transfer`: `Copy`, `Move`, `Delete`, `Pack`,
  `Unpack`, with their names (`copy`, ...) and the words of the jobs window.
  The scripting host, the window and the command line use that type.
- **One description of a job**, `JobSpec`: kind, sources, destination,
  options (conflict, check, parallelism, retries, limit, `trash`), and for a
  pack its `PackSpec` (format, level, whether encrypted). It is what the
  journal stores.
- **Every kind is planned or run as the queue runs a copy.** Unpack is a copy
  plan from the members of the archive. Delete to the trash is a plan of
  `Trash` steps (new in `pnxr-ops`: idempotent, one per item; a provider with
  no bin gets ordinary removal steps). Pack is one stream, so it runs as a
  whole job: the sizes come from a planning pass for the progress bar, and
  a pack interrupted by a restart starts over (its partial file is removed).
- **Passwords never reach the journal.** The password of an encrypted pack
  or of a protected archive goes in with `submit_with_password`, lives in
  memory for the job, and a restored job that needs it fails with a message
  that says to start it again.
- **A real report.** `JobReport` (done, skipped, failed, bytes) is counted
  from the outcomes of the steps in the journal (a pack reports what the
  writer did) and is what `copy`, `move` and `job` return to scripts.
- **`job(kind, args)` in API 2.** `kind` is a name above; `args` is a map:
  `sources`, `destination`, `conflict`, `trash`, `format`, `level`,
  `password`. Unknown keys fail with `InvalidArgument`. `copy`, `move` and
  `delete` stay, as short forms. Without a queue (the command line, tests)
  the host runs the job on a private queue of its own, so there is one
  engine, not two.
- **Conflicts: the less destructive of the two.** The window applies
  `ConflictPolicy::at_most_as_destructive_as`: a script that asks for
  `overwrite` while the setting is "ask" gets "ask"; a script that asks for
  `fail` or `skip` gets it even if the setting would replace.
- **Trash through the queue, quick when small.** Deleting with the trash on
  submits a delete job with `trash` set. Fewer items than
  `transfers.trash_instant_below` (default 20, 0 = never) set `immediate`,
  which starts the job at once even when all places are taken, so deleting
  three files does not wait behind a big copy.

## Consequences

- Pack, unpack and trash deletions show in the jobs window with progress,
  and can be cancelled (a cancelled pack removes its partial archive).
- `pnxr pack --queue` and `pnxr unpack --queue` queue the work like `cp
  --queue`; a password is refused there, since it is never stored.
- Deleting inside a synchronization still runs before its copies, outside
  the queue, because the order matters; the copies are jobs as before.
- API 2 gains `job` (adding an operation does not change the
  version); the changelog of the API says so.
