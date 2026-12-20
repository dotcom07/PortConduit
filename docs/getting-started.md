# Get started with PortConduit

Use macOS 14 or later (Apple Silicon). Wine also requires Rosetta 2.

Download installers directly from a trusted publisher. Each container
has its own Windows C: drive. Wine does not sandbox Windows programs.

## Desktop app

Install the preview from Terminal. The app uses an ad hoc signature and lacks
Apple notarization, so macOS may block it if you download the ZIP in a browser.
The [installer](../script/install.sh) downloads and verifies the archive for you.

```sh
curl -fsSL https://raw.githubusercontent.com/dotcom07/PortConduit/main/script/install.sh | bash
open /Applications/PortConduit.app
```

Or build from a local checkout (requires [Rust](https://rustup.rs/) and Xcode Command Line Tools):

```sh
./script/build_app.sh
open ./local/dist/PortConduit.app
```

1. Open **Wine Runtime** and install WineCX. For PDF printing, install Ghostscript here too.
2. In **Containers**, enter a name, choose a printer or **No Printer**, and click **Create Container**.
3. In that container, click **Install .EXE…** and select your installer.
   Use **Run .EXE…** to launch the installed program.

For a known module, use **Modules & Browser**. Setup replaces the module's
container, so back up any files you need first.

For websites that require a Windows viewer, check the [module catalog](../modules/README.md),
install **[PortConduit Bridge](https://chromewebstore.google.com/detail/ccocdilknjamilicicfelonicafkpjom)**
from the Chrome Web Store, and click **Connect Native Messaging** in **Modules & Browser**
(see the [Chrome extension guide](../extension/README.md)).

## Command line

Installing `PortConduit.app` also links `portconduit` to `~/.local/bin/portconduit`.
If you built from source, run `./local/bin/portconduit` from the repository root
(or run `./script/install_runtime.sh` to install WineCX directly).

For a generic Windows installer, use `--no-module` to skip filename matching.
Install your app in a container named `my-app`, replacing the example path
with your installer. Open the container in Finder to locate the installed program.

```sh
./local/bin/portconduit install ~/Downloads/MySetup.exe --prefix my-app --interactive --no-module
./local/bin/portconduit container open my-app
```

Run the program in the same container using its path on your Mac.

```sh
./local/bin/portconduit run "/path/to/MyApp.exe" --prefix my-app
```

For more options, run `./local/bin/portconduit --help`.

Keep installers, private documents, and logs out of Git. Never commit certificate
URLs or tokens.
