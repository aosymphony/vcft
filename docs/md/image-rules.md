---
kind: reference
topic: image-rules
---

# VCFT image rules

## What an image must have before a container starts from it

*Consumers: operators, security*

## A rule

| Part | What it says |
|---|---|
| `--target` | the images it is for: a registry (`quay.io`), a repository (`docker.io/library`), one image (`docker.io/library/nginx`), or `*` for every one |
| `--key` | a public key (a PEM file); it is kept in the rule, the file is not needed later; repeatable, a signature by one of the keys is enough |
| `--unsigned` | what happens without such a signature: `refuse` (the default) · `warn` · `allow` |

```sh
aoex vcft create image-rule --target quay.io/team --key team.pub
aoex vcft create image-rule --target docker.io --unsigned warn
aoex vcft list image-rules
aoex vcft delete image-rule --target docker.io
```

`--vulnerable`, `--severity` and `--scan-age` say what its scan must show: [`image-scans.md`](image-scans.md).

- **The editions**: the enterprise edition refuses the start. The open edition checks the same and warns: the container starts, the warning is an event, and `create image-rule` says so.
- Without a rule nothing changes: every image starts, and no registry is asked.
- `add image-rule` and `remove image-rule` are aliases of `create image-rule` and `delete image-rule` for one release: the call runs as the new command and says so (VCFT1010W).
- The most exact rule is in force; a second rule for the same images replaces the first.
- A rule without a key lets no signature count: with `refuse`, no image of that source starts. A rule about vulnerabilities alone has `--unsigned allow`.
- The rules are the estate's: `image-rules.yaml` in vcft's directory of the estate store, on a single node in `$AO_HOME/config/vcft`. Rules that cannot be read never mean "no rules": they refuse every start (open edition: warn).
- Adding and removing a rule needs the permission `configure`; every change and every refusal is an event (`list events`).

## Which starts are checked

| Start | Checked |
|---|---|
| `run container`, `start container`, `restart container`, `start pod`, `restart pod` | yes, on Podman; on Docker Engine `start` and `restart` |
| `update container`, `update pod` with another image, `apply stack`, `update stack` | yes, before anything is stopped |
| `rollback …`, `revert snapshot`, an update that is put back | no: a way back brings back what ran before |
| a start that is not vcft's (the engine itself after a reboot, systemd, a person's `podman start`) | no |
| Kubernetes and the other platforms | no: vcft says so (`VCFT1098W`), their own admission decides |

## How a signature is checked

1. The image on the engine has a digest; the signature must name that digest, or one that leads to it: the index of an image of several platforms, or the registry's manifest of the same image.
2. The signatures stand beside the image in its registry. vcft reads the ones cosign, podman and skopeo make there (`sha256-<digest>.sig`) and cosign's sigstore bundles.
3. The check is made here, with the rule's keys (ECDSA, RSA or Ed25519). What was read is kept in `$AO_DATA/vcft/signatures`, so a start does not need the registry again; the check itself is made anew at every start.
4. Signatures without a key of your own (a certificate of a public authority, "keyless") are not read: they need that authority's trust root.

- An image that was made here and is in no registry has no signature: a rule for `localhost` says what happens with those.
- `verify image` makes the same check and starts nothing.

## Signing an image

```sh
aoex cert create key --file team.pem --algorithm ec-p256 --public-file team.pub
aoex vcft push image --target localhost/web:1 --name quay.io/team/web:1
aoex vcft pull image --source quay.io/team/web:1
aoex vcft sign image --target quay.io/team/web:1 --key file:/secure/team.pem
```

- `--key` is a reference (`file:`, `safe://…`, `env:`), never the key itself; the key is ECDSA P-256 in PEM (PKCS #8).
- The signature is put beside the image, with the engine's credentials (`podman login`); signatures that are there stay. cosign reads it: `cosign verify --key team.pub --insecure-ignore-tlog=true …` (no public log is written).
