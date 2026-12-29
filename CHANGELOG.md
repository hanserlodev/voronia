# Changelog

Todas las versiones notables de Voronia se documentan en este archivo. El formato sigue [Keep a Changelog](https://keepachangelog.com/es/1.1.0/) y el proyecto respeta [Semantic Versioning](https://semver.org/lang/es/).

## [Unreleased]

### Added

- **Reconstrucción real `reGraph` desde Heightmap** (Bloque 7): estampas procedurales FMG (`+ Hill`, `+ Pit`, `+ Range`, `+ Trough`, `+ Strait`, `Mask Edges`, `Invert X`), selector de las 14 plantillas y reconstrucción de costas en modo *Keep Countries* o *Regenerate All*.
- **Pinceles multicapa y creadores interactivos** (Bloque 8): pinceles de lienzo para `Culture`, `Religion`, `Province`, `Biome` y `Zone`; creadores punto a punto con vista previa para `+River`, `+Route` (`Road`/`Trail`/`Sea`) y `Ruler` (distancia en km); fusión de estados (`Merge States`) y alta de zonas (`+ Add Zone`).
- **Economía avanzada y religión consciente de rutas** (Bloque 9): ventanas `Compare Market Prices`, `Production Chains` y `Trade Shipment Details` (clic derecho sobre envíos animados en capa `trade`); expansión religiosa con costo reducido sobre `cells.routes`.
- **Herramientas secundarias y diálogos nativos** (Bloque 10): `Elevation Profile`, `Temperature Graph`, `World Configurator` (latitud, vientos y precipitación con recálculo en vivo de clima y biomas), `Submap / Transform` y diálogos nativos del SO (`rfd 0.18` con `xdg-portal`) para abrir `.map`/`.vorn`, guardar como y exportar PNG/SVG.
- **Actualizaciones incrementales de GPU (`DirtyFlags`)** (Bloque 11): los pinceles sobre el lienzo actualizan solo los buffers GPU afectados in-place (`layer_sync.rs`), sin recrear el `Renderer`; cargadores de assets extraídos a `assets.rs`.
- **Mesa de trabajo cartográfica y arranque sin argumentos**: barra superior de comandos (`New`, `Open`, `Save`, `Export`, `Undo`, `Redo`, `Fit`, `Minimap`, `Panel` colapsable), pestaña `Tools` agrupada por categorías, tema marítimo pizarra/azul Prusia y hoja de inicio de dos columnas al abrir `vor` sin archivo.

### Fixed

- **Pulido cartográfico en zoom**: iconos de burgs con bordes proporcionales en anillo suave de 24 segmentos y punto central en capitales, anclas de puerto proporcionadas debajo del marcador, etiquetas de burgs centradas arriba del icono con halo blanco, `water_gap` extruido únicamente hacia el agua y uniones redondeadas en fronteras.
- **CI/CD en verde**: actualizados `serde_json` (`1.0.157`), `rustix` (`1.1.7`), `serde` (`1.0.230`) y `rfd` (`0.18.0`), añadido `deny.toml`, caché de Cargo (`Swatinem/rust-cache@v2`), `taiki-e/install-action@v2` para `cargo-audit`/`cargo-deny` y 3 lints de Clippy 1.97 en `vor-sim`.

## [0.5.0] - 2026-12-27

Paridad completa de ventanas, editores y vistas generales de Azgaar FMG + pulido visual y de UX.

### Added

- **Overviews flotantes estilo FMG** (`Tools → Overviews`): `States`, `Provinces`, `Cultures`, `Religions`, `Burgs`, `Diplomacy` (solo lectura), `Rivers`, `Biomes`, `Lakes`, `Routes`, `Goods`, `Markets` (con panel de stock/precios), `Trade Deals`, `Production`, `Heightmap Editor`, `Markers`, `Notes`, `Zones`, `Namesbases` (con generador de muestras), `Charts` y `Minimap` interactivo.
- **Editores completos**: `Burg` (población, grupo, tipo, toggles MFCG Citadel/Plaza/Walls/Shanty/Temple), `Biome` (color/habitability/cost), `Lake` (grupo), `River` (tipo/width/borrado), `Heightmap` (pinceles `Raise`/`Lower`/`Smooth`/`Flatten`, transformaciones globales y recálculo de biomas y ríos).
- **Pulido de UX FMG**: atajos de teclado (`0`/`Home`/`F` reset zoom, `M` minimapa, flechas pan, `+`/`-` zoom, `Esc` desactiva pincel/modales), círculo de radio de pincel en vivo sobre el cursor y barra inferior enriquecida (celda, altura, bioma, estado, burg y río).

### Fixed

- Eliminadas las franjas horizontales y esquinas blancas fuera de la costa fractal en `landmass` y `heightmap`.
- Coordenadas cuadradas 1:1 según proporción del canvas, placas `#goodsBurgs` compactas con autoescala por zoom y contraste de batimetría oceánica ajustado a FMG.

## [0.4.0] - 2026-12-02

Generación procedural nativa completa, economía/rutas/animación de comercio, corrección de paridad visual e hidrológica de ríos, y herramientas funcionales de edición en UI.

### Added

- Generación procedural nativa (`vor-sim::worldgen`, `vor-app::worldgen`, `vor --generate`) con 14 plantillas de heightmap, clima, biomas, hidrología, culturas, estados, provincias, religiones, burgs, 43 namebases Markov, rutas (Urquhart + Dijkstra), 71 bienes, mercados y deals.
- Animación de comercio (`vor-render::trade_animation`) con lotes de deals y marcadores en movimiento sobre `cells.routes`.
- Undo/redo por snapshots (20 pasos, `Ctrl+Z` / `Ctrl+Y`) y rebuild automático del estado GPU tras ediciones.
- Edición de culturas y ríos (`vor-edit::culture`, `vor-edit::river`), pinceles de terreno y fronteras (`vor-edit::brush`), alta/baja de burgs, regeneración parcial y pestañas `Tools` / `Options` / `Info` funcionales.

### Fixed

- Render de ríos (`vor-render::river`, `svg_export`): usa `offset` directamente en píxeles de mapa como en FMG (`getRiverPath`), en lugar de `get_width(offset) / distance_scale`.
- Hidrología nativa (`vor-sim::river`): `cell_path` ordenado de fuente a desembocadura incluyendo celdas de confluencia/boca, `parent_river` y diferenciación de `width_factor` entre cauce principal y afluentes.
- Preset inicial alineado con FMG (`Political map`) y `Preset::apply` limpio desde `LayerFlags::none()`.

## [0.3.0] - 2026-08-16

Paridad ampliada de Human Geography y primeras capas económicas tipadas.

### Added

- Conversión de altura a unidades reales (`Settings::height_m`, port de `getHeight` de Azgaar) aplicada
  al tooltip de hover y al tab Info — las alturas de tierra usan `(h - 18)^exponent` y el mar sale
  negativo, igual que FMG. (Doc: `docs/analysis/height-units-and-cell-tooltip.md`).
- Tooltip de celda al pasar el cursor (estilo Azgaar, centrado abajo).
- Motor común de isolines para states, provinces, cultures, religions y zones.
- Generación nativa determinista de states, provinces, cultures y religions en `vor-sim`.
- Modelos tipados para goods, markets y trade deals, con importación desde slots `[41]`, `[42]` y `[43]`.
- Render inicial de goods, markets y trade.
- Barras de población rural y urbana, iconos de burgs y rutas suavizadas con Catmull-Rom.
- Diagnósticos de cobertura de landmask y paridad de Human Geography.

### Changed

- Heightmap renderizado como **bandas de isoline rellenas** (`build_heightmap_band_mesh`, `isoline.rs`)
  con rampa Spectral/"bright" (`heightmap.rs`), paridad con el facetado de Azgaar; el océano queda
  excluido (`height < 20`).
- La capa de climatología **Temperature** portada de Azgaar (`draw-temperature.ts`): bandas de isolines
  rellenas sobre la grilla (`temperature.rs`), `step = max(round(|min-max|/5), 1)`, cadena con
  `connect_vertices` (paridad exacta), relax 1-de-cada-4 + vértices de borde, y color
  `scheme(1 - (t-tMin)/delta)` con la rampa espectral (tMin=-50, delta=100); rectángulo base del mapa
  con el color de `minTemp`.
- La capa de precipitación portada de Azgaar (`drawPrecipitation` en `layers.js`): círculos azules
  `#003dff` centrados en cada celda de tierra (height ≥ 20) con precip > 0, radio
  `rn(sqrt(prec/4)/(cells/10000)⁰·²⁵, 2)` (modulador por densidad de celdas), en `precipitation.rs`.
- La capa de textura (canvas/paper) se dibuja **al inicio de Pass 1** como fondo (REPLACE) en vez de
  post-filtro; el océano usa pipeline alpha-blend (`ocean_pipeline`) y baja `alpha 0.55` para que el
  papel se vea tras el mar. (Doc: `docs/analysis/texture-background-render-fix.md`).
- Logs de `TextSystem` (`text.rs`) rebajados de `info!` a `trace!` (ruido).

### Fixed

- El océano ya no tapa la textura de papel (mezcla alfa en `renderer.rs`).
- Las capas semitransparentes usan composición alfa real.
- Los water gaps regionales usan la misma geometría raw que sus fills.
- Los borders usan aristas Voronoi compartidas sin duplicar segmentos.
- El exportador PNG incluye el stencil de landmask.
- Los índices de layers ya no desplazan los toggles al registrar capas económicas.

## [0.2.0] - 2026-07-30

Primer lanzamiento comunitario.

### Added

- GitHub community health files: `CODE_OF_CONDUCT.md`, `CONTRIBUTING.md`, `SECURITY.md`, templates de issues (bug + feature request) y PR.
- Fixture `Sorvik-2026-07-24-23-39.map` (Azgaar 1.138.0) committeado en `crates/vor-import/tests/reference/` para que los tests de handshake corran en cualquier checkout, sin depender de rutas locales.
- Documentación reorganizada en carpetas temáticas: `docs/phases/`, `docs/analysis/`, `docs/layers/`, `docs/plans/`, `docs/ui/`.

### Changed

- Versión del workspace: `0.1.0` → `0.2.0` (los 8 crates comparten la versión vía `version.workspace = true`).
- Todo el código, comentarios, docs y strings en runtime traducidos al inglés (repo público).
- Rutas absolutas locales (`/home/<user>/...`) eliminadas de tests y benchmarks; ahora usan rutas relativas a `CARGO_MANIFEST_DIR`.
- Plan maestro renumerado (§22–§28) tras eliminar la sección de integración con Atenea; el roadmap queda en §22.
- Metadata de versión en tests de `.vorn` ahora usa `env!("CARGO_PKG_VERSION")` en lugar de valores hardcodeados.

### Removed

- Referencias al proyecto Atenea del plan maestro, README y código.
- Skill local de desarrollo (`.opencode/`) del control de versiones — es configuración privada del maintainer.
