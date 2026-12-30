---
kind: reference
topic: console
---

# VCFT console

## The container console in the GUI — a terminal into the container, its log, its power, full screen

*Consumers: operators, engineers, security reviewers*

## What it is

- The container counterpart of vvft's VM console: a window of vcft's Containers view, opened by a running container's ⧉ console button (its row in the Containers list, or the container's own window); ☰ logs opens it on its Logs tab.
- Three parts: the toolbar (the power acts, the tabs **Terminal** and **Logs**, full screen, the session's state), the console itself, a hint line.
- The window frame (the roaming window, its toolbar, the veil over a screen with no session) and the full-screen slim bar are vvft's console's, the same markup and look; one shared component for both is the step after both are merged.

## The terminal

- An interactive shell inside the container: `aoex vcft exec container --container <uri> --tty true` (bash where the image has it, else sh), run by the guip daemon's vcft worker in a pseudo-terminal of its own.
- The browser draws it with xterm.js (npm `@xterm/xterm`, an exact pinned version, bundled with the GUI — no CDN); the fit add-on (`@xterm/addon-fit`) keeps its size to the window, and a resize reaches the shell.
- The bytes go over one websocket, `GET /api/v1/vcft/console` on the vcft worker: the browser's first message names the container and carries the GUI session's token and the terminal's size (`{"target", "token", "cols", "rows"}` — the token in the message, never in a URL); the daemon's first answer is `{"ok": true, …}` or why not; then binary frames are the terminal's bytes both ways, a text frame `{"resize":[cols,rows]}` sets the size.
- The websocket is opened only for a valid GUI session with the `operate` permission (the console permission until it exists); without accounts on the estate the gate is open, as every gate is.
- A container that is not running has no terminal: the tab says so and offers Start.
- A container of an engine beside Podman has the same terminal: the same command opens the engine's own session (`nerdctl exec`, `crictl exec`, `incus exec`, `lxc exec`, `lxc-attach`, `machinectl shell`, `apptainer exec instance://…`); a Wasm module has none and the answer says why (`providers.md`).
- Closing the window, the tab or the browser closes the session: the terminal hangs up, and vcft ends the shell inside the container (HUP, then KILL after a second) — an exec session outlives its client in Podman (conmon holds it), so the shell notes its pid in `/tmp/.vcft-session-<id>` of the container, and the file goes with the session.

## A container on a platform reached over its API

- The same window and the same command serve a container on a Docker Engine or a Proxmox LXC platform (`providers.md`, Platforms): `aoex vcft exec container --container <platform-uri>/<container> --tty true`.
- Docker Engine: vcft makes an exec in the container and the connection to the engine becomes the terminal; the window's size follows through the exec's resize; a hung-up session is ended inside the container by the pid its shell noted.
- Proxmox LXC: the container's own console (`termproxy`, a one-time ticket, then a websocket carrying Proxmox's terminal protocol) — a login prompt, as `pct console` shows it; Ctrl-] leaves it from a terminal, closing the window does in the GUI.
- Proxmox VE 8 refuses API tokens at the terminal's websocket: the platform's credentials carry `USER` and `PASSWORD` for it, beside or instead of the token.
- The Logs tab follows a Docker container's log; a Proxmox container keeps its log inside, and the tab says that logs are not offered there.
## The terminal on a Kubernetes platform

- The same command and the same window: `aoex vcft exec container --container <platform>/<namespace>/<pod>/<container> --tty true`, run by the worker in its pseudo-terminal; the browser's side is unchanged.
- vcft opens the pod's `exec` on the cluster's API and upgrades it to a websocket in the subprotocol `v5.channel.k8s.io` (else `v4.channel.k8s.io`, `channel.k8s.io`): every binary message starts with its channel — 0 what is typed, 1 the container's output, 2 its error output, 3 how the command ended (its exit code), 4 the terminal's size (`{"Width":cols,"Height":rows}`).
- The stream under the websocket is TLS with the cluster's CA (and the client certificate where the credentials are one), checked before anything is sent: the certificate names the cluster's address as a subject alternative name, one that carries it only in its common name is refused; the token goes in the upgrade's headers inside that stream, never on a command line.
- The shell is bash where the image has it, else sh, with `TERM=xterm-256color`; the terminal's size is sent at the start and at every resize.
- The session needs the rights `get` and `create` on `pods/exec` (`verify engine` asks them); without them the API's refusal is said and no session is recorded as opened.
- Closing the window hangs up: vcft closes the websocket and ends the shell inside the container by its pid (HUP, then KILL), as on Podman — the pid file `/tmp/.vcft-session-<id>` goes with the session.
- The end of the input (a pipe, not a terminal) is Ctrl-D typed; a shell that does not take it is ended after two seconds.
- Start, Stop, Pause and Kill have no meaning for a container of a pod and are refused; Restart is the rollout restart of the pod's workload.

## The audit

- Every session is recorded twice, append-only: in vcft's events (`list events`, `VCFT1070I` opened, `VCFT1071I` closed) and in the guip daemon's audit lines of the family's messages.
- A record names who (the GUI session's account, else the OS user), when it opened, the container, how it ended (exit code, closed by the browser) and how long it lasted.
- What is typed is never recorded: the audit is of the session, not of its keystrokes.
- On env=prod a console session is a notice (results.md, the events of the platforms).

## The logs

- The **Logs** tab follows the container's log: `aoex vcft logs container --container <uri> --follow true --tail 200`, streamed by the worker as server-sent events (`GET /api/v1/vcft/logs?target=<uri>`).
- Pause stops the scrolling (the lines keep coming); Clear empties the view; the stream ends when the container stops and says so.

## The toolbar

- Start · Stop · Restart · Pause or Unpause · Kill: the power acts of `POST /api/v1/vcft/operate/<act>` (the `operate` permission), each the vcft command of its name.
- A button is enabled only where the act can be done from the container's state (Start for a stopped one, Unpause for a paused one); Kill asks first.
- The state is shown beside the container's name and read again after every act.

## Full screen

- The **Full screen** button (and F11 inside the window) puts the terminal on the whole screen through the browser's Fullscreen API.
- In full screen a slim bar sits at the top centre: the container's name and state, **Exit full screen**, and the power acts; it hides after two seconds without the mouse near the top edge and comes back when the mouse is there.
- Esc leaves full screen (the browser's own key); the terminal keeps its session and resizes to the window again.

## A viewer

An account that holds `read` and `view-sessions` but not `operate` (the role viewer) looks into a container and changes nothing (op/ao rights-management.md).

| a viewer may | a viewer may not |
|---|---|
| `show container`, `status container`, `logs container` (the Logs tab), `top container`, `stats container`, `show image` | `list files`, `show file` (the Files tab — `operate`: a container's files hold its passwords and keys), `exec container` and `attach container` (the Terminal tab — `operate`), the power acts, every change |

- `list files` and `show file` (`--file` to a new file of this host) copy the path out through the engine (`podman cp` / `docker cp <container>:<path> -`, a tar stream read by vcft): nothing runs in the container. Podman and Docker; a Kubernetes container's files are copied through exec and are not offered.
- `logs`, `top` and `stats` run in the calling process, not as a wlen job (op/clap `wl_launch` LOOKS), so a viewer is not asked the `run` permission.
- A viewer may WATCH an operator's terminal read only (op/vvft console.md "View only": `GET /api/v1/console/sessions`, `GET /api/v1/console/watch`); every look is in the daemon's audit lines.
- Proven by the CLI scenarios `viewer-access` (accounts, the access check enforced: the reads pass, `list files`, `show file`, `exec`, `attach`, `stop`, `kill` are refused with exit 3 and the engine is never asked) and `files`.

## What is not here

- A graphical desktop of a container (VNC, RDP) — a container's console is its terminal.
- `attach container` (the container's own main process) on the CLI only: the GUI's terminal is always an exec session, so a closed window never stops the container's main process.
