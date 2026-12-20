
## Where to put hooks

| Directory                              | For                          |
|----------------------------------------|------------------------------|
| `/usr/lib/image-updater/pre-update.d/` | packages and image makers    |
| `/etc/image-updater/pre-update.d/`     | system administrators        |

Rules:

* Hooks run in name order. Use a number prefix: `10-verify-provenance`.
* A file in `/etc/...` replaces a file with the same name in `/usr/lib/...`.
* A link to `/dev/null` in `/etc/...` disables the hook with the same name in
  `/usr/lib/...`.
* Names that start with `.` or end with `~`, `.rpmnew`, `.rpmsave` or
  `.rpmorig` are ignored.

## What a hook gets

* Standard input: none (`/dev/null`).
* Standard output and standard error: shown in the **Details** section.
* Environment:
  * `IMAGE_UPDATER_BACKEND` — `rpm-ostree` or `bootc`
  * `IMAGE_UPDATER_VERSION` — the image-updater version

## Which user runs the hook

The hook runs as the same user as the update command:

| Packages                                   | Update command       | Hook runs as      |
|--------------------------------------------|----------------------|-------------------|
| `image-updater`, `image-updater-qt`        | `rpm-ostree upgrade` | the desktop user  |
| `bootc-updater`, `bootc-updater-qt` | `bootc upgrade` | root (with pkexec) |
When the helper runs as root, every hook file must be owned by root and must not
be writable by group or others.

## Fail closed

The helper checks **all** hooks before it runs any of them. If one hook is not
executable, is not a regular file, or (as root) has unsafe ownership or
permissions, the helper does not start the update.

## Limits (please review)

* The hook is a check in this application only. A user can still run
  `rpm-ostree upgrade` or `bootc upgrade` in a terminal, or the automatic
  update timer can run. The hook does not replace a policy in the update tool
  itself.
* The hook runs before the update tool pulls the image. If the registry gets a
  new image between the hook and the pull, the update tool can deploy an image
  that the hook did not check. To prevent this, the hook should verify the image
  that the update will deploy, or the update should deploy by digest. Tell us if
  you need image-updater to pass a digest to the update command.

## Example

```sh
#!/bin/sh
# /usr/lib/image-updater/pre-update.d/10-verify-provenance
set -eu
echo "Verifying build provenance ($IMAGE_UPDATER_BACKEND)..."
exec /usr/libexec/my-image/verify-provenance
```

Test it from a terminal:

```sh
/usr/libexec/image-updater/image-updater-helper --backend rpm-ostree
```
