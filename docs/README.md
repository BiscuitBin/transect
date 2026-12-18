---
title: "Documentation map"
kind: "project"
audience: ["user", "contributor", "maintainer", "operator", "agent"]
canonical_for: ["documentation_navigation"]
requires: []
---

# Documentation map

Every page below is registered in `manifest.yml`, owns at least one topic, and is
reachable from here; `just check-docs` enforces all three.

Transect is an observability tool that captures information about an application, its
runtime and its state, and publishes it so it can be queried.

This repository holds Transect's in-application client: a Rust core, a Rust client API
and a Python client. It is a scaffold: the client has no behaviour yet beyond reporting
its version. [Decision 0013](decisions/0013-client-mvp.md) adopts the client's MVP and
authorises its code; none of it is built.

## Start here

- [Purpose and scope](project/purpose-and-scope.md): what the client is, and what this repository does not do.
- [Repository map](project/repository-map.md): where everything lives.
- [Glossary](project/glossary.md): the words this repository uses precisely.
- [Open decisions](project/open-decisions.md): what is not decided yet, and what each blocks.
- [Clone to green](tutorials/clone-to-green.md): from a fresh clone to a passing gate.

## How to

- [Develop locally](how-to/develop-locally.md)
- [Maintain dependencies](how-to/maintain-dependencies.md)
- [Work with the specifications](how-to/work-with-the-specs.md): the client specification, its open questions and its two gates.
- [Cut a release](how-to/release.md)

## Understand

- [Architecture](explanation/architecture.md): the three crates and their dependency direction.

## Look up

- [Commands](reference/commands.md)
- [Quality gates](reference/quality-gates.md)

## Decide

- [Architecture decisions](decisions/README.md)

## Run it

- [Troubleshooting](operations/troubleshooting.md)
- [Scheduled maintenance](operations/maintenance.md): advisories, fuzzing, mutation testing and the API reference site.
