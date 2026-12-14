# Get started with PortConduit

Use macOS 14 or later with [Rust](https://rustup.rs/) and the Xcode Command Line
Tools installed. On Apple silicon, Wine also requires Rosetta 2.

Download installers directly from a trusted publisher. Each container
has its own Windows C: drive. Wine does not sandbox Windows programs.

## Desktop app

Run these commands in Terminal from the repository root.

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

For websites that require a Windows viewer, check the [module catalog](../modules/README.md)
for setup instructions and follow the [Chrome extension guide](../extension/README.md).

## Command line

For a CLI-only setup, run the following from the repository root to build
PortConduit and install WineCX. If you built the [desktop app](../apps/PortConduit/README.md)
and installed WineCX above, you can skip this step.

```sh
./script/install.sh
```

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
