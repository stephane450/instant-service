[English](README.md) | [Français](README.fr.md)

# InstantService

**From field to browser.**

An open-source industrial automation, web-based SCADA and energy management platform for industrial installations and Building Management Systems (BMS).

Built primarily with **Rust**, InstantService brings data acquisition, application logic, graphical visualization and energy analytics together around a shared industrial object model.

![Rust](https://img.shields.io/badge/Rust-backend-orange) ![License](https://img.shields.io/badge/license-Apache%202.0-blue) ![Status](https://img.shields.io/badge/status-active%20development-lightgrey) [![Download the latest Windows x64 ZIP](https://img.shields.io/github/v/release/stephane450/instant-service?label=Windows%20x64%20ZIP&color=0078D4)](https://github.com/stephane450/instant-service/releases/latest/download/instant-service-windows-x64.zip)

[Object model](#one-installation-one-shared-model) · [SCADA](#web-scada-and-faceplates) · [DXF plans](#large-scale-dxf-floor-plans) · [Energy](#energy-manager) · [Getting started](#getting-started) · [Documentation](#documentation)

![Web Designer: AHU graphics, symbol library and properties](docs/screenshots/designer-current.png)

*Screenshot of the local application using project demonstration data, October 14, 2026.*

## One installation, one shared model

A pump, an air handling unit, a sensor or a meter is described as a reusable object with attributes, behavior and graphical representations. Mapping connects attributes to field data: application logic and interfaces work with objects rather than Modbus addresses, OPC UA NodeIds or BACnet objects.

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/architecture-en-dark.svg">
  <img alt="InstantService functional architecture: Modbus, OPC UA and BACnet acquisition" src="docs/screenshots/architecture-en-light.svg">
</picture>
</p>

The industrial types `IoInt`, `IoFloat`, `IoBool` and `IoString` combine a value, quality and timestamp. The language, schedulers, HMI and services share runtime instances.


## Automation with the IS language

IS is a domain-specific language integrated into the InstantService runtime. It supports templates, single inheritance, typed attributes, functions, methods, alarms and global sections, as well as parallel execution with `spawn` / `join`.

Example from the [bundled test project](examples/demo/).

```text
template FaceplatePump {
    attribute running: bool = false;
    attribute motor: FaceplateMotor;
}

global faceplate_demo {
    pump: FaceplatePump {
        running: true,
        motor: new FaceplateMotor {}
    };
    pump2: FaceplatePump {
        motor: new FaceplateMotor {}
    };
}
```

`FaceplateMotor` is defined separately in the project. These instances can be used by application logic, acquisition and faceplates.

The integrated IS editor supports code changes through hot reload. The `locked` keyword can protect critical definitions.

[IS syntax](docs/language/SYNTAX.md) · [Templates](docs/language/TEMPLATES.md) · [Types](docs/language/TYPES.md) · [Alarms](docs/language/ALARMS.md)

## Web SCADA and faceplates

The browser-based Designer enables the creation of SVG supervisory graphics with dynamic properties, bindings, animations and actions. The symbol library includes HVAC equipment, valves, pipes, ducts and instrumentation.

A faceplate associates an IS template with a reusable graphical representation. Relative expressions such as `this.running` or `this.motor.speed` are resolved in the context of the selected instance.

![Pump faceplate: running state, motor speed and IS mapping](docs/screenshots/faceplate-supervision.png)

*The same representation can be used for `faceplate_demo.pump` and `faceplate_demo.pump2`.*

The HMI runtime uses WebSocket Pub/Sub: clients subscribe to the data required by their views, with heartbeat, reconnection, caching and replay mechanisms.

[Designer](docs/designer/EDITEUR_AVANCE.md) · [Expressions](docs/designer/EXPRESSIONS.md) · [Symbol library](lib/graphics/README.md) · [WebSocket](docs/architecture/WEBSOCKET.md)

## Large-scale DXF floor plans

The Designer turns ASCII DXF drawings into SVG backgrounds. The Rust engine keeps the geometry in memory so you can preview changes to layers, blocks and text filters without rereading the file. The [sample hospital plan](simul/dxf/README.md) contains over 370,000 graphical primitives.

| DXF import | Room supervision |
|:---:|:---:|
| [![Full hospital floor plan and layer controls in the Designer](docs/screenshots/dxf-plan.png)](docs/screenshots/dxf-plan.png) | [![Temperature and relative humidity in ten patient rooms in wing A](docs/screenshots/dxf-supervision.png)](docs/screenshots/dxf-supervision.png) |

*Select **Chambres DXF** on the demo home screen. The [BACnet/IP simulator](simul/README.md#bacnetip) updates temperature and relative humidity readings for ten rooms in [Demo_DXF](examples/demo/views/Demo_DXF.json).*

## Historian and industrial acquisition

Modbus, OPC UA and BACnet acquisition feed attributes in the object model. The integrated OPC UA server can also expose global sections and their instances to external applications. BACnet integration uses the Rust library `rustbac-client`. REST and WebSocket complement these interfaces.

The Historian uses QuestDB to store time-series data. Attributes to be recorded are declared using `historized` in the IS model.

[Modbus](docs/integrations/MODBUS.md) · [OPC UA](docs/integrations/OPCUA.md) · BACnet · [Historization](docs/language/TEMPLATES.md#historisation)

## Energy Manager

The Energy Manager uses historical data to analyze consumption and energy performance.

![Occupant view: consumption history with alert overlays](docs/screenshots/energy-occupant-alert-overlay.png)

- **Metering and submetering**: hierarchical locations, end uses, cumulative readings, power integration and unallocated consumption without double counting.
- **Historical trends and comparisons**: up to eight series, cumulative or daily consumption and CSV export.
- **Configurable KPIs**: formulas combining constants, Historian readings, meters and other KPIs; recalculation for each interval and partial coverage indicators.
- **Personal dashboards**: configurable widgets saved per account and project.
- **Persistent alerts**: thresholds, time windows, hysteresis depending on the rule, SQLite registry; acknowledgment separate from return to normal and explicit validation of cumulative meter reading decreases.
- **Occupant view**: read-only access according to user permissions.

[Energy documentation](docs/energy/README.md) · [KPI](docs/energy/KPI.md) · [Dashboards](docs/energy/ENERGY_DASHBOARDS.md) · [Alerts](docs/energy/ENERGY_ALERTS.md)

## Scheduling and administration

`StateScheduler` objects support weekly schedules with multiple states, validity periods, seasonal schedules and holiday-specific intervals. The `Holidays` type complements the calendars.

Mapping between `StateScheduler` and BACnet `Schedule` objects supports weekly schedules (`Weekly_Schedule`) and calendar exceptions (`Exception_Schedule`), connecting scheduling in the IS object model with scheduling in BMS equipment.

Administration includes authentication, users, profiles and module-level permissions. The Axum server supports HTTPS/TLS.

[Scheduling](docs/schedulers/STATESCHEDULERS.md) · [Holidays](docs/schedulers/HOLIDAYS.md) · [Permissions and authentication](docs/internals/rights-and-auth.md)

## AI-assisted engineering

The optional `assistant` module supports engineering in the IS editor and Designer. It can propose model or graphical changes using the project context. Proposals are presented to the user, who can choose to apply or reject them.

The module supports local Ollama or ChatGPT through an account connection, as well as integrated document retrieval (RAG).

[IS AI reference](docs/language/AI_REFERENCE.md) · [Designer AI reference](docs/designer/AI_REFERENCE.md)

## Technical architecture

<p align="center">
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/technical-en-dark.svg">
  <img alt="InstantService technical architecture: Interface Web — HTML · SVG · CSS · JavaScript; Web communication — REST · WebSocket; Server and runtime — Rust · Tokio · Axum; IS language — Logos · LALRPOP · AST — Dedicated interpreter; Historian — QuestDB — Time series; Persistence — SQLite — Alert registry" src="docs/screenshots/technical-en-light.svg">
</picture>
</p>

[Architecture overview](docs/architecture/overview.md) · [Hot reload impact](docs/internals/hot-reload-impact.md)

## Getting started

**First sign-in**. Username `admin`, initial password `admin`. The server requires a password change on first sign-in.

### Prerequisites and build

Install stable Rust through rustup, Cargo and the OpenSSL development libraries appropriate for your platform. On Windows, also install the Visual Studio C++ build tools (MSVC). On macOS, install the Apple command-line tools (`xcode-select --install`) and, for example, `brew install openssl@3 pkg-config`.

Building also requires the OPC UA patch referenced in `Cargo.toml` (`vendor/opcua-0.12.0`). This path must be available in the source tree used for the build.

### Run the test project

On a fresh clone, copy the contents of [examples/demo/](examples/demo/) to the local `project/` directory. From the repository root, run the command for your shell.

```powershell
Copy-Item -LiteralPath 'examples/demo' -Destination 'project' -Recurse
```

```bash
cp -R examples/demo project
```

If `project/` already exists, back it up and move it aside before copying. The test project includes the original IS examples and schedules, the `main` view with faceplates, air handling and heating substation views, and 856 test meters organized by building, floor, and usage. QuestDB history is populated separately.

Start the server from the repository root. On first startup, it automatically generates a self-signed HTTPS certificate if the configured certificate is missing. The server reports certificate creation in the console and in the application log. Your browser may show a trust warning.

```bash
cargo run
```

Open `https://127.0.0.1:3030`. [Permissions and authentication](docs/internals/rights-and-auth.md)

On Windows, `build-windows.ps1` supplies default OpenSSL paths if the environment variables are missing. On macOS, if necessary, set `OPENSSL_DIR` with `export OPENSSL_DIR="$(brew --prefix openssl@3)"`.

### Configuration

The supplied server configuration uses `127.0.0.1:3030` by default. Check the TLS certificate and key paths before starting. QuestDB is required for historical data and calculations that depend on it.

- [Server configuration](config/server_config.json): address, port, TLS, modules and language.
- [Historian configuration](config/historian_config.json): QuestDB connection.
- [AI configuration](config/ai_config.json): optional assistant.

The interface is available in French and English. The `ui` section defines the default language and whether users can select their own language.

[Configuration guide](docs/server/CONFIGURATION.md)

## Documentation

| Topic | References |
| --- | --- |
| Architecture | [Overview](docs/architecture/overview.md), [WebSocket](docs/architecture/WEBSOCKET.md) |
| Language | [Syntax](docs/language/SYNTAX.md), [Templates](docs/language/TEMPLATES.md), [Types](docs/language/TYPES.md) |
| SCADA | [Designer](docs/designer/EDITEUR_AVANCE.md), [Expressions](docs/designer/EXPRESSIONS.md) |
| Energy | [Energy guides](docs/energy/README.md), [Trend component](docs/internals/historian-trend-component.md) |
| Integration | [Modbus](docs/integrations/MODBUS.md), [OPC UA](docs/integrations/OPCUA.md), BACnet |
| Operations | [Configuration](docs/server/CONFIGURATION.md), [Authentication](docs/internals/rights-and-auth.md) |

## Project origins

The origins of InstantService date back to 2012, with an initial implementation in C++, using Flex and Bison for language analysis and MQTT for data exchange.

From its first generation, the project relied on an industrial object model featuring templates, instances, attributes and methods. The graphical Designer used Qt and QGraphicsView, while supervisory graphics were already accessible in a browser using HTML and SVG.

These concepts have endured through several iterations. In 2024, I started the current generation using Rust and web technologies, building on these experiments and fifteen years of professional experience in building automation and supervision.

Independently developed, InstantService embraces openness, interoperability and reusability. Its release under the Apache 2.0 license aims to share this engineering approach and encourage technical exchange.

## Project status and contributions

InstantService is under active development. APIs and components may evolve. Automated tests cover the language, runtime, energy calculations, alerts and web interfaces, among other areas.

Performance, resilience and suitability for security requirements must be validated for each industrial deployment. The project makes no claim of industrial certification.

User feedback, use cases, issue reports and contributions are welcome.

See the [roadmap](ROADMAP.md#english) for the next stages of the project.

## License

InstantService is released under the [Apache License 2.0](LICENSE).
