# Ri

Ri is a rewrite of the [Pi](https://pi.dev) coding-agent harness in
[Rattle](https://github.com/anthropics/rattle), Anthropic's Rust-like verified systems language.

The aim is a small, fast, single-binary harness that behaves like Pi where the model can see the
difference: the same four tools (`read`, `bash`, `edit`, `write`), the same schemas and result strings,
the same agent loop.

**Status: the reference build works; the Rattle build is pending.** Ri's source is compiled by two
compilers. Built with `rustc`, `ri` already runs end to end and matches recordings of the real Pi on
nine scenarios, request for request. The Rattle compiler is still being bootstrapped in CI, so there
is no Rattle-built binary yet.
[PLAN.md](PLAN.md) lists every stage and the check each one has to pass.

## Why Rattle

- Programs compile to static x86-64 Linux executables with no runtime to start, so start-up cost is
  close to zero.
- The compiler can prove a crate memory-safe. Ri keeps its parsing and text logic in a crate with no
  foreign code so that those proofs can be switched on.

## Limits you should know about

- Rattle is a research preview. It is not security audited and its authors say not to use it for
  production. Ri inherits that.
- Rattle only targets x86-64 Linux.
- Rattle has no process spawning or TLS. Ri calls libc for child processes and runs `curl` for HTTPS, and
  that code is outside what Rattle verifies.
- Like Pi, Ri has no permission system. The model can run any shell command as you.

## Layout

| Path | Contents |
|---|---|
| `PLAN.md` | Stages and their verification checks |
| `docs/research/` | Notes on Pi's behaviour and on what Rattle can do |
| `crates/` | Ri's source: `ri_json`, `ri_text`, `ri_edit`, `ri_wire`, `ri_os`, `ri_tools`, `ri_agent`, `ri_cli`, the `ri` binary and the `ri_selftest` runner |
| `tests/faux/` | A scripted fake model server and recordings of what Pi sends to it |
| `CONTRIBUTING.md` | The coding rules that keep the source acceptable to both compilers |
| `ci/toolchain/` | Scripts that bootstrap the Rattle compiler in resumable segments |
| `.github/workflows/` | CI |

## Credits

Ri is an independent project. It is not affiliated with or endorsed by the Pi authors or Anthropic.
Pi is MIT licensed, copyright Earendil Inc. Rattle is Apache-2.0 licensed, copyright Anthropic PBC.
See [NOTICE](NOTICE).

## Licence

[MIT](LICENSE)
