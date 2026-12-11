---
kind: reference
topic: image-scans
---

# VCFT image scans

## The known vulnerabilities of an image

*Consumers: operators, security*

```sh
aoex vcft scan image --target docker.io/library/nginx:1.27
aoex vcft scan images                      # every named image of the engine
aoex vcft list scans
aoex vcft show scan --target docker.io/library/nginx:1.27
aoex vcft show sbom --target docker.io/library/nginx:1.27       # enterprise edition
```

## What a result says

| Part | Meaning |
|---|---|
| found | the vulnerabilities by severity: critical, high, medium, low, unknown; each with its package, the installed version and the version it is repaired in |
| database of | when the vulnerability database was made: what became known later is not in the result |
| packages | how many packages the scanner read |
| out of support | the image's distribution is no longer maintained: newer vulnerabilities of it are missing |

- **Not scanned is never clean.** Without a database, or when the scanner finds no package it knows (an image of one static program, for example), the command says NOT SCANNED, ends with exit 1 and keeps no result.
- When the database cannot be updated, the one that is here is used, and its date is said (`VCFT1101W`).
- The last scan of an image is kept in the estate's store (`vcft/scans`), on a single node in `$AO_DATA/vcft/scans`.

## A limit before a start

The image rules ([`image-rules.md`](image-rules.md)) hold an image to its scan:

```sh
aoex vcft create image-rule --target docker.io --unsigned allow --vulnerable refuse --severity critical --scan-age 7d
```

- `--vulnerable refuse` (or `warn`): an image that is not scanned, whose scan used an older database than `--scan-age`, or that has a vulnerability from `--severity` on.
- A start never scans: run `scan images` on a schedule, daily for example.

## The scanner

| Part | Origin | Licence |
|---|---|---|
| Trivy 0.76.2 | `ghcr.io/aquasecurity/trivy`, named by its digest; run as a container of the node's own rootless Podman | Apache-2.0 |
| its vulnerability database (about 2 GB on disk) | Trivy's public repositories, updated by each scan when it is older than a day | Apache-2.0; its entries come from the distributions, the National Vulnerability Database and the GitHub Advisory Database (CC BY 4.0), each under its own terms |
| the database of Java archives | fetched when an image has some | as above |

- AO ships neither: the node fetches both at the first scan.
- The image is read from an archive, without a network; only the database's update has one.
- A site without a way out sets its own copies: `vcft.scanner.image` and `vcft.scanner.database`.
- An image on another node of the estate is scanned there.
