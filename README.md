## Issues

If you notice any bugs or missing features, you can let us know by opening an issue [here](https://norisk.gg/issues).

## License
This code is originally forked and still uses a small amount of code from [LiquidLauncher](https://github.com/CCBlueX/LiquidLauncher).

Therefore, this project is also subject to the [GNU General Public License v3.0](LICENSE). This does only apply for source code located directly in this clean repository. During the development and compilation process, additional source code may be used to which we have obtained no rights. Such code is not covered by the GPL license.
This project entirely or partially for free and even commercially. However, please consider the following:

- **You must disclose the source code of your modified work and the source code you took from this project. This means you are not allowed to use code from this project (even partially) in a closed-source (or even obfuscated) application.**
- **Your modified application must also be licensed under the GPL** 

Do the above and share your source code with everyone; just like we do.

## Compile it yourself!

### Prerequisites
- **Node.js** (v20.19 or higher) - [Download here](https://nodejs.org/en/download)
- **Rust** (latest stable) - [Install here](https://www.rust-lang.org/tools/install)
- **Yarn** package manager - `npm install -g yarn`

### Setup Instructions
1. Clone the repository:
   ```bash
   git clone --recurse-submodules https://github.com/NoRiskClient/noriskclient-launcher
   cd noriskclient-launcher
   ```

2. Install dependencies:
   ```bash
   yarn install
   ```

3. Start development mode:
   ```bash
   yarn tauri dev
   ```

4. Build for production:
   ```bash
   yarn tauri build
   ```

### Local backend
Debug builds can talk to a locally running backend instead of production/staging:
```bash
NRC_API_BASE=http://127.0.0.1:47180/api/v1 yarn tauri dev
```
`NRC_API_BASE_<SERVICE>` points a single service (first path segment, e.g. `LAUNCHER`, `MCREAL`, `COSMETICS`, `CORE`, `FRIENDS`, `PAYBACK`) at another base and wins over `NRC_API_BASE`; every other service stays on production/staging:
```bash
NRC_API_BASE_COSMETICS=http://127.0.0.1:8083/api/v1 NRC_API_BASE_LAUNCHER=http://127.0.0.1:<port>/api/v1 yarn tauri dev
```
Each environment signs device tokens with its own `DEVICE_JWT_SECRET`, so a service you run locally only accepts tokens from a local launcher-backend: override `LAUNCHER` together with the service you test. Authenticated calls to the remaining prod services will then return 401, public ones keep working.

`NRC_WS_BASE` sets the live websocket base (default: derived from the resolved HTTP base of the `launcher`/`mobile` service). Active overrides are logged at startup. Release builds ignore these variables.

### Skipping the first-start questions
Automated tests in a fresh installation can start without the terms, analytics, welcome and ads questions:
```bash
NRC_LAUNCHER_DIR=/tmp/nrc-launcher NRC_SKIP_FIRST_RUN=1 yarn tauri dev
```
Nothing is accepted or stored, so analytics and ads stay off. It only works together with an absolute `NRC_LAUNCHER_DIR`; release builds ignore both variables.

## Contributing
We appreciate contributions. So if you want to support us, feel free to make changes to NoRisk source code and submit a pull request.
