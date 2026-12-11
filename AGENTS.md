# AGENTS.md

libprocessing is a Rust library that implements the Processing API on top of Bevy and wgpu. Bindings for C, Python, WebAssembly, and Node.js wrap the library. The project is R&D, so APIs change often.

Read these files before you change code:

- [`docs/principles.md`](docs/principles.md) has the API design rules, the immediate-mode model, and the error-handling contract.
- [`CONTRIBUTING.md`](CONTRIBUTING.md) has the LLM contribution policy. A human submits the PR and is accountable for it.

## Set up the dev environment

1. Install Rust with `rustup`. The minimum version is `rust-version` in the root [`Cargo.toml`](Cargo.toml). Run `rustup update stable` if the build rejects your toolchain.
2. Clone with submodules. The `lygia` shader library is a submodule.

	```bash
	git clone --recurse-submodules git@github.com:processing/libprocessing.git
	# or, in an existing clone:
	git submodule update --init
	```

3. Install the command runner and the Python tools.

	```bash
	cargo install just
	curl -LsSf https://astral.sh/uv/install.sh | sh
	```

4. On Linux, install the system packages that CI installs. The list is in [`.github/actions/setup/action.yml`](.github/actions/setup/action.yml). GLFW must be 3.4 or newer. The README has a WSL fix for an older distro GLFW.
5. Install these only for the targets you touch:
	- Web: `rustup target add wasm32-unknown-unknown` and `cargo install wasm-pack`.
	- Node: Node.js and `npm install` in `crates/processing_node`.
	- Visual test: Python 3.11 or newer as `python3`, and `npm install -g odiff-bin`.
6. Run `just` to list the tasks. Run `cargo build --workspace` to confirm the setup.

The `justfile` sets `PROCESSING_ASSET_ROOT` to `./assets`. Set it yourself when you run an example outside `just`.

## Find your way around the workspace

| Path | Contents |
| --- | --- |
| `src/` | The `processing` crate. It creates the Bevy `App` and re-exports the API through `prelude`. |
| `crates/processing_core` | Shared config, constants, errors (`ProcessingError`), noise, and `app_mut`, which gives a function access to the thread-local `App`. |
| `crates/processing_render` | The renderer. `src/lib.rs` holds the public API functions, such as `graphics_apply_filter`. WGSL shaders live in `shaders/` and `src/render/`. |
| `crates/processing_input`, `_audio`, `_midi`, `_osc`, `_webcam`, `_cuda` | Optional subsystems. |
| `crates/processing_glfw` | GLFW windowing for examples and bindings. |
| `crates/processing_ffi` | The C ABI. `build.rs` runs cbindgen and writes `include/processing.h`. |
| `crates/processing_pyo3` | The `processing-py` Python package and its examples. |
| `crates/processing_wasm` | WebAssembly bindings with a JavaScript API. |
| `crates/processing_node` | Node.js bindings through napi-rs. |
| `tools/generate_stubs` | Generates the `.pyi` stubs for `processing_py`. |
| `examples/` | Rust examples. Each one has an `[[example]]` entry in the root `Cargo.toml`. |
| `tests/visual` | The screenshot regression test. `cases.toml` lists the cases. |
| `lygia/` | A git submodule. Don't edit it. |

Don't commit generated files. `.gitignore` excludes `processing.h`, the `.pyi` stubs, and the Node build output.

## Add a feature

A feature starts in a core crate and then reaches each binding. Recent feature PRs show the pattern. Run `git show --stat 0397114` (filter color space) or `git show --stat db26a0f` (image operations) to see one.

1. Implement the behavior in the owning crate, usually `processing_render`. Put ECS work in a module system that takes `In<T>` parameters. Expose it as a `pub fn` in `crates/processing_render/src/lib.rs` that calls `app_mut`. `docs/principles.md` shows this pattern.
2. Return `error::Result<T>`. Add a `ProcessingError` variant for each new failure case. Use `unwrap` and `expect` only for invariants whose failure means a renderer bug.
3. Return an `Entity` handle for each object that outlives the call, and add a destroy function for it. Never return a pointer to library memory.
4. Add the C binding in `crates/processing_ffi/src/lib.rs`. Name it `processing_<type>_<action>` and wrap the body in `error::check`. Prefer a separate function for each variant over an overloaded function.
5. Add the Python binding in `crates/processing_pyo3/src/`. Use the Processing name in snake case. Add an example under `crates/processing_pyo3/examples/`.
6. Add the WebAssembly binding in `crates/processing_wasm` and the Node binding in `crates/processing_node` when the feature applies to those targets.
7. Add or update a Rust example in `examples/` and register it in the root `Cargo.toml`.
8. Add a case to `tests/visual/cases.toml` for every feature that renders.
9. Update `docs/api.md` when the user-facing API changes.

Keep each PR to one feature. Split a large change into stacked PRs.

## Test and validate

CI runs four jobs on every PR. Run the same commands locally before you push. Each one must pass with no warnings.

```bash
cargo fmt --all -- --check
RUSTFLAGS="-D warnings" cargo clippy --workspace
RUSTFLAGS="-D warnings" cargo test --workspace
RUSTFLAGS="-D warnings" cargo build --workspace
```

Write unit tests next to the code in a `#[cfg(test)]` module. `crates/processing_audio/src/tests.rs` and `crates/processing_render/src/light.rs` are examples. A test asserts behavior that a caller can observe. It does not assert internal state.

Run the code you changed. A passing compile does not prove that a sketch draws the right thing.

```bash
cargo run --release --example <name>   # a Rust example
just py-run <file>.py                   # a Python example, rebuilds the extension first
just wasm-build                         # when you touched processing_wasm
just node-build                         # when you touched processing_node
just docs-build                         # when you changed Python signatures or docs
```

### Visual regression test

The visual test renders each case in `tests/visual/cases.toml` and compares the screenshot to a baseline from `main`. CI runs it on a software Vulkan driver (lavapipe) and fails the PR when a screenshot differs by more than the threshold.

To check a change locally, render on `main` and on your branch with the same GPU, then compare.

```bash
git switch main && just visual-render target/visual/baseline
git switch - && just visual-render
just visual-compare target/visual/baseline
```

Open `target/visual/report/report.html` to see the diffs. To render fewer cases, pass `--only <case>`, as in `just visual-render target/visual/actual --only rectangle`. A GPU other than lavapipe renders slightly different pixels, so compare only screenshots from the same machine.

When a rendering change is deliberate, a maintainer adds the `deliberate-rendering-change` label to the PR. Explain the change in the PR description.

## Open a PR

- Branch from `main`. Rebase on `main` before you push.
- Write a commit title as one short sentence that ends with a period, such as `Filter color space.` GitHub appends the PR number when it squashes.
- Keep the diff to the change. Don't reformat unrelated code or add commented-out code.
- In the description, say why the change exists and what it changes for the user. List the examples and tests that you ran.
- Say whether you used an LLM and how. `CONTRIBUTING.md` asks for this.
- Don't push to `main`, force-push a shared branch, or publish a release.
