# Changelog

## 2.0.0-rc.2 · 24 December 2026 · [public pre-release](https://github.com/nihat1nci/nisaba-go/releases/tag/v2.0.0-rc.2)

- Keep memory reads and skill editing independent of the calling client's build directory. Use a fresh working directory for each request under the validated local user profile. Retain the two-second default budget, 37 file checks and separate worker.
- Restore RC1 through the project rollback mechanism. No global TEMP or TMP setting changes.
- Add the original Nisaba logo, bilingual quick start, verified review example and case-by-case input measurements.

## 2.0.0-rc.1 · 24 December 2026 · private candidate

- Bundle Maestro planning, offline simulation and recovery with local context selection, repository scans and opt-in memory for three Windows clients.
- Apply the upstream CPython 3.14 HTTP fix. Retain the isolated per-request worker, complete file verification and deferred imports. See [security](SECURITY.md).
- Version the shared installation independently of core and plugin metadata. Support controlled project upgrades from M12 and restoration of its pinned runtime. Review the older security status before rollback.
- Ship [installation and removal](README.md), compatibility notes, attribution, checksums, a signed inventory and a CycloneDX SBOM. Keep the old NEE archive separate. No settings or personal history are imported.

## M12 · previous private beta

Reduced isolated note-read overhead and added explicit symbol preference. Historical M12 measurements in the source tree refer to that earlier binary. Use the release evidence for current timings.
