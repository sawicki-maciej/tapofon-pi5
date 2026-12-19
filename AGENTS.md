# Working on Tapofon

Tapofon plays albums selected with NFC cards. The three repositories under
`sawicki-maciej` are `tapofon-pi5` (NixOS and Rust), `tapofon-paneld`
(knob firmware and USB protocol), and `tapofon-case` (enclosure and stands).

- Use English for code, comments, commits and documentation. Update the linked
  Polish README with changes to the English instructions. The display is Polish.
- Never commit household data, logs with identifiers, private keys, credentials,
  factory backups or build products. Use `nas.example`, `192.0.2.0/24`,
  `00:00:5E:00:53:xx` and conspicuously synthetic UIDs. Keep state off Git
  and out of the Nix store. Review staged files and run the secret scan.
- Keep commits small, with imperative subjects and a reason. Pin build inputs
  and Actions by version or digest and update pins independently. CI uses
  read-only permissions and produces artifacts with SHA-256 checksums.
- Obtain maintainer approval before changing the protocol, pin assignments,
  geometry, licensing, adding a new dependency licence, changing these rules,
  or publishing a release. Record unresolved gaps in issues.
- Record revision, tools, environment and results. Distinguish compilation,
  simulations and physical checks. The prototype is unverified on hardware.

## Pi 5

Run from the root on Linux with the tools in the README.

```sh
bash scripts/check
nix flake check --no-build
nix build --dry-run .#sdImage
```

- The flake is the deployment entry point. Keep both locks, source Rust from the
  pinned flake for deployment and run Clippy with warnings denied. Require a
  successful native ARM64 image job for image changes. A plan alone is insufficient.
- Forbid unsafe Rust. Avoid panics, unchecked indexing and unbounded waits.
  Prefer typed errors, contextual diagnostics at boundaries and structured logs
  without identifiers. Isolate blocking I/O from Tokio. Bound subprocesses and
  use fixed arguments. Use injected interfaces, pure transitions, fakes, a real
  null-output MPD and a pseudo-terminal for tests.
- A held card must never repeat. Removal keeps playing. Unknown cards leave the
  queue intact. Boot and recovery stay silent until a deliberate tap. Never replay
  a stale request. Keep the knob limit. USB failure must leave playback independent.
- Keep SPI0 chip select on GPIO5 (pin 29) via Device Tree. Cover LSB-first
  transfers in tests. Use group permissions, stable serial paths and the GPIO
  character device by line name if direct GPIO access is necessary.
- The panel repository owns the wire format. Update the pinned snapshot and
  run its fixtures after an upstream change. Keep host customisation at build
  time. Use shared typed Nix options, explicit runtime inputs, ShellCheck,
  non-root services, hardening, ordered startup, restart backoff, bounded logs
  and read-only automounts with timeouts. Never bump stateVersion routinely.
- Validate and version state formats in /var/lib/tapofon-local, replace files
  atomically and protect credentials with mode 0600. Preserve state and a
  working generation through upgrades. Test recovery from missing peripherals.
