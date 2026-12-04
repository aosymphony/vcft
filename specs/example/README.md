# VCFT examples

What ships under `specs/example`: one runnable workflow per example (`wf/`). This page is what the GUI's examples documents window shows for the vcft family.

## The workflows — `wf/`

| Example | What it does |
|---|---|
| `vcft-ubuntu-container` | pulls the official Ubuntu 24.04 image (`docker.io/library/ubuntu:24.04`, verified by the digest its registry's index names), creates the container `ao-example-ctr` from it, starts it, runs `grep PRETTY_NAME /etc/os-release` inside |
| `vcft-container-update` | makes `ao-example-ctr` again from a newer Ubuntu image, reads which software it has, and rolls back |
| `vcft-ubuntu-container-cleanup` | stops and deletes `ao-example-ctr`; the image is kept |

- The first and the last are idempotent: run again, they find what is there and do only what is missing.
- They act on the engine `ENGINE` names (default `podman:///user`, the caller's own Podman) — its own store, the one `CONTAINERS_STORAGE_CONF` names when set.
- The container console of the GUI opens on `ao-example-ctr` once it runs (Containers ▸ `ao-example-ctr` ▸ Console).

## Policies — group `govern`

| Example | Command | What it shows |
|---|---|---|
| `set-policy-get-policy` | `set policy`, `get policy` | the parameters of `add engine` (--label env=lab) stored as policy `lab-engines`: a dry run, version 1, version 2, shown by `get policy` (all, by name, by name@version, JSON); a foreign flag and an unknown name refused |
