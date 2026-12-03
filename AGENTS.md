# AGENTS.md — Voronia

Motor nativo en Rust + wgpu (reimplementación de Azgaar's Fantasy Map Generator). Workspace de 8 crates, versión compartida en `[workspace.package]`, toolchain pineada en `rust-toolchain.toml` (1.97.1).

## Dónde está la verdad

- `docs/plans/master-plan.md`: arquitectura y modelo de datos. Roadmap en **§22**, objetivos de rendimiento en **§23** (la skill referencia §23/§24, está desactualizada).
- `docs/plans/human-geography-parity.md`: plan operativo de la Fase 7 (generación procedural nativa).
- `docs/phases/`, `docs/layers/`, `docs/analysis/`: registro cronológico por fase, specs de capas y análisis de paridad con Azgaar.
- `.opencode/skills/voronia-dev/references/status.md`: estado más reciente, decisiones y bloqueos. Es **local** (`.opencode/` está en `.gitignore`): léelo si existe; si no, manda el plan maestro. Si ambos difieren, gana el plan maestro.
- La skill `voronia-dev` también define el protocolo de checkpoint/compactación a 160K tokens y el registro de fase; carga antes de tocar código.

## El hallazgo que rompe el import si se ignora

El `.map` de Azgaar **no contiene la geometría** (grid, vecinos, vértices): solo atributos indexados por número de celda. Hay que regenerar grid → Voronoi → repack **bit-exacto** desde la semilla del header. Una malla aunque sea ligeramente distinta deja los atributos mal ubicados **sin ningún error visible**. Consecuencias:

- No sustituir el port propio de Delaunay/Voronoi/Alea por crates upstream (`delaunator`, etc.). El port vive en `vor-import` y en `vor-render/src/prng/alea.rs`.
- Todo test de geometría/import se valida contra mapas reales de Azgaar, nunca contra generadores de Voronia (sería circular). Fixture: `crates/vor-import/tests/reference/Sorvik-2026-07-24-23-39.map` (Azgaar 1.138.0, commit `51d8e3e`), con `alea-1.0.1.original.js` y fixtures JS de delaunay/grid/regraph/voronoi al lado.

## Comandos

```sh
cargo build --workspace
cargo test --workspace --locked
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings -D clippy::unwrap_used -D clippy::expect_used -D clippy::panic
```

CI (`.github/workflows/ci.yml`, Ubuntu, rama `main`) corre eso mismo más `cargo audit` y `cargo deny check advisories bans licenses sources` y gitleaks. `cargo-audit` y `cargo-deny` **no** vienen instalados: `cargo install cargo-audit --locked` / `cargo install cargo-deny --locked`.

`clippy.toml` permite `unwrap`/`expect`/`panic` **solo en tests**; en código de biblioteca CI los prohíbe. Para datos externos usa `Result` con contexto; `expect("por qué")` solo en invariantes imposibles de violar.

Visor con un mapa real (tanto `vor-app` como `vor-cli` llaman a `vor_app::run_cli()`):

```sh
cargo run -p vor-cli -- crates/vor-import/tests/reference/Sorvik-2026-07-24-23-39.map
```

Uso real del binario: `vor <path-to-.map> [--export-vorn]`; `--export-vorn` exporta headless a `<mismo nombre>.vorn`. Logs vía `EnvFilter` (default `vor_app=info,vor_render=info,vor_import=info`); subir con `RUST_LOG=debug`.

## Reglas de arquitectura (duras)

- `vor-core`: modelo de datos puro, base del workspace, no depende de otros crates del workspace.
- `vor-render`: solo **lee** el World Data Model; nunca muta ni depende de `vor-import`. Si una función de render necesita escribir o lógica de import, va en `vor-edit` o `vor-core`.
- `vor-sim` y `vor-edit` son los únicos mutadores del modelo; `vor-app` orquesta y nadie depende "hacia arriba" de él.
- Atributos por celda en Structure-of-Arrays (`Vec<u8>`, `Vec<u16>`, ...), no array de structs.
- Todo lo generativo recibe semilla explícita: misma semilla + parámetros = output byte-idéntico. Nunca `rand::thread_rng()` en un generador.
- `thiserror` para errores de librería, `anyhow` en binarios; `tracing`, nunca `println!`/`eprintln!`.
- Detalle completo en `CONTRIBUTING.md` y en `references/conventions.md` de la skill.

## Testing y flujo

- `vor-render/tests/gpu_pipeline_smoke.rs` se auto-salta si no hay adapter de GPU: no es un fallo.
- Commits Conventional Commits (`feat:`, `fix:`, `docs:`, ...). Rama de trabajo `main` (CI apunta a `main`, aunque el plan maestro §26 diga `master`).
- Código, nombres y comentarios en inglés; documentación/prosa para hanserlodev en español y tuteo.
- `.opencode/` y `agent_state_checkpoint.md` están en `.gitignore`: **no commitearlos**, aunque el protocolo de mantenimiento de la skill diga lo contrario (el `.gitignore` manda desde que el repo es público).
