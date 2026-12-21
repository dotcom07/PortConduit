import Foundation

struct RuntimeStatus: Codable {
    let stateRoot: String
    let runtimeRoot: String
    let wineInstalled: Bool
    let wineBin: String?
    let gsInstalled: Bool
    let gsBin: String?
    let brewAvailable: Bool
    let gsPkgURL: String?
    let nativeHostInstalled: Bool?
    let extensionConnected: Bool?

    var isNativeHostInstalled: Bool {
        nativeHostInstalled ?? false
    }

    var isExtensionConnected: Bool {
        extensionConnected ?? false
    }

    enum CodingKeys: String, CodingKey {
        case stateRoot = "state_root"
        case runtimeRoot = "runtime_root"
        case wineInstalled = "wine_installed"
        case wineBin = "wine_bin"
        case gsInstalled = "gs_installed"
        case gsBin = "gs_bin"
        case brewAvailable = "brew_available"
        case gsPkgURL = "gs_pkg_url"
        case nativeHostInstalled = "native_host_installed"
        case extensionConnected = "extension_connected"
    }
}

struct ModuleItem: Codable, Identifiable {
    let id: String
    let name: String
    let description: String
    let installed: Bool
    let prefix: String
    let executable: String
    let installerFilename: String?
    let capabilities: String
    let hasBridge: Bool
    let recommendedPrinter: String?
    let patchCount: Int

    enum CodingKeys: String, CodingKey {
        case id, name, description, installed, prefix, executable, capabilities
        case installerFilename = "installer_filename"
        case hasBridge = "has_bridge"
        case recommendedPrinter = "recommended_printer"
        case patchCount = "patch_count"
    }
}

struct ContainerItem: Codable, Identifiable {
    var id: String { name }
    let name: String
    let path: String
    let driveC: String
    let initialized: Bool
    let printers: [String]

    enum CodingKeys: String, CodingKey {
        case name, path, initialized, printers
        case driveC = "drive_c"
    }
}

struct CupsPrinterItem: Codable, Identifiable, Equatable {
    var id: String { name }
    let name: String
    let displayName: String

    enum CodingKeys: String, CodingKey {
        case name
        case displayName = "display_name"
    }
}

struct PrinterListResult: Codable {
    let prefix: String
    let cupsPrinters: [String]
    let cupsPrinterDetails: [CupsPrinterItem]?
    let winePrinters: [String]

    var resolvedCupsPrinters: [CupsPrinterItem] {
        if let details = cupsPrinterDetails, !details.isEmpty {
            return details
        }
        return cupsPrinters.map { CupsPrinterItem(name: $0, displayName: $0) }
    }

    enum CodingKeys: String, CodingKey {
        case prefix
        case cupsPrinters = "cups_printers"
        case cupsPrinterDetails = "cups_printer_details"
        case winePrinters = "wine_printers"
    }
}

struct UpdateCheck: Decodable, Equatable {
    let currentVersion: String
    let latestTag: String
    let latestVersion: String
    let updateAvailable: Bool
    let prerelease: Bool
    let assetName: String
    let downloadURL: String
    let checksumsURL: String
    let releaseURL: String
    let releaseNotes: String
    let appPath: String?
    let inPlaceSupported: Bool

    enum CodingKeys: String, CodingKey {
        case currentVersion = "current_version"
        case latestTag = "latest_tag"
        case latestVersion = "latest_version"
        case updateAvailable = "update_available"
        case prerelease
        case assetName = "asset_name"
        case downloadURL = "download_url"
        case checksumsURL = "checksums_url"
        case releaseURL = "release_url"
        case releaseNotes = "release_notes"
        case appPath = "app_path"
        case inPlaceSupported = "in_place_supported"
    }
}

struct StagedUpdate: Decodable, Equatable {
    let check: UpdateCheck
    let stageDir: String
    let stagedApp: String
    let targetApp: String
    let archiveSha256: String

    enum CodingKeys: String, CodingKey {
        case check
        case stageDir = "stage_dir"
        case stagedApp = "staged_app"
        case targetApp = "target_app"
        case archiveSha256 = "archive_sha256"
    }
}

struct CommandOutput {
    let exitCode: Int32
    let stdout: String
    let stderr: String
}

enum ConduitCLI {
    /// Finds the `portconduit` Rust CLI binary in bundle Helpers, repo local/bin, target/release, or PATH.
    static func resolveBinary() -> URL? {
        let fm = FileManager.default

        if let envBin = ProcessInfo.processInfo.environment["PORTCONDUIT_CLI_BIN"],
           fm.isExecutableFile(atPath: envBin)
        {
            return URL(fileURLWithPath: envBin)
        }

        // Bundled inside PortConduit.app/Contents/Helpers/portconduit
        let bundleHelper = Bundle.main.bundleURL
            .appendingPathComponent("Contents/Helpers/portconduit")
        if fm.isExecutableFile(atPath: bundleHelper.path) {
            return bundleHelper
        }

        // Walk upward from current directory and executable path to locate a repo checkout
        var searchRoots: [URL] = [URL(fileURLWithPath: fm.currentDirectoryPath)]
        if let exeURL = Bundle.main.executableURL {
            searchRoots.append(exeURL.deletingLastPathComponent())
        }

        for start in searchRoots {
            var dir = start
            for _ in 0..<8 {
                let localBin = dir.appendingPathComponent("local/bin/portconduit")
                if fm.isExecutableFile(atPath: localBin.path) {
                    return localBin
                }
                let releaseBin = dir.appendingPathComponent("target/release/portconduit")
                if fm.isExecutableFile(atPath: releaseBin.path) {
                    return releaseBin
                }
                let debugBin = dir.appendingPathComponent("target/debug/portconduit")
                if fm.isExecutableFile(atPath: debugBin.path) {
                    return debugBin
                }
                let parent = dir.deletingLastPathComponent()
                if parent.path == dir.path { break }
                dir = parent
            }
        }

        let userLocal = fm.homeDirectoryForCurrentUser.appendingPathComponent(".local/bin/portconduit")
        if fm.isExecutableFile(atPath: userLocal.path) {
            return userLocal
        }
        return nil
    }

    static func resolveExtensionDir() -> URL? {
        let fm = FileManager.default
        let bundled = Bundle.main.bundleURL.appendingPathComponent("Contents/Resources/extension")
        if fm.fileExists(atPath: bundled.path) {
            return bundled
        }
        var dir = URL(fileURLWithPath: fm.currentDirectoryPath)
        for _ in 0..<8 {
            let ext = dir.appendingPathComponent("extension")
            if fm.fileExists(atPath: ext.appendingPathComponent("manifest.json").path) {
                return ext
            }
            let parent = dir.deletingLastPathComponent()
            if parent.path == dir.path { break }
            dir = parent
        }
        return nil
    }

    static func run(
        arguments: [String],
        onLine: (@Sendable (String) -> Void)? = nil
    ) async -> CommandOutput {
        guard let bin = resolveBinary() else {
            return CommandOutput(
                exitCode: 127,
                stdout: "",
                stderr: "Could not find `portconduit` CLI binary. Build it first with `cargo build --release`."
            )
        }

        return await withCheckedContinuation { continuation in
            DispatchQueue.global(qos: .userInitiated).async {
                let process = Process()
                process.executableURL = bin
                process.arguments = arguments

                let outPipe = Pipe()
                let errPipe = Pipe()
                process.standardOutput = outPipe
                process.standardError = errPipe

                var outData = Data()
                var errData = Data()
                let lock = NSLock()

                outPipe.fileHandleForReading.readabilityHandler = { handle in
                    let chunk = handle.availableData
                    if chunk.isEmpty { return }
                    lock.lock()
                    outData.append(chunk)
                    lock.unlock()
                    if let text = String(data: chunk, encoding: .utf8), !text.isEmpty {
                        onLine?(text)
                    }
                }
                errPipe.fileHandleForReading.readabilityHandler = { handle in
                    let chunk = handle.availableData
                    if chunk.isEmpty { return }
                    lock.lock()
                    errData.append(chunk)
                    lock.unlock()
                    if let text = String(data: chunk, encoding: .utf8), !text.isEmpty {
                        onLine?(text)
                    }
                }

                do {
                    try process.run()
                    process.waitUntilExit()
                } catch {
                    outPipe.fileHandleForReading.readabilityHandler = nil
                    errPipe.fileHandleForReading.readabilityHandler = nil
                    continuation.resume(
                        returning: CommandOutput(
                            exitCode: 1,
                            stdout: "",
                            stderr: "Failed to start portconduit: \(error.localizedDescription)"
                        )
                    )
                    return
                }

                outPipe.fileHandleForReading.readabilityHandler = nil
                errPipe.fileHandleForReading.readabilityHandler = nil
                let remOut = outPipe.fileHandleForReading.readDataToEndOfFile()
                let remErr = errPipe.fileHandleForReading.readDataToEndOfFile()
                lock.lock()
                outData.append(remOut)
                errData.append(remErr)
                lock.unlock()

                continuation.resume(
                    returning: CommandOutput(
                        exitCode: process.terminationStatus,
                        stdout: String(data: outData, encoding: .utf8) ?? "",
                        stderr: String(data: errData, encoding: .utf8) ?? ""
                    )
                )
            }
        }
    }

    static func installStagedUpdateAndRelaunch(_ staged: StagedUpdate) {
        let pid = ProcessInfo.processInfo.processIdentifier
        let script = """
        for _ in $(seq 1 100); do
          kill -0 "$1" 2>/dev/null || break
          sleep 0.2
        done
        TARGET="$2"
        STAGED="$3"
        STAGE_DIR="$4"
        PREV="$STAGE_DIR/previous.app"
        if [ -e "$TARGET" ]; then
          [ "$(defaults read "$TARGET/Contents/Info" CFBundleIdentifier 2>/dev/null)" = "org.portconduit.PortConduit" ] || exit 1
          mv "$TARGET" "$PREV" || exit 1
        fi
        if ! /usr/bin/ditto "$STAGED" "$TARGET" || ! /usr/bin/codesign --verify --deep --strict "$TARGET"; then
          rm -rf "$TARGET"
          [ -d "$PREV" ] && mv "$PREV" "$TARGET"
          exit 1
        fi
        mkdir -p "$HOME/.local/bin"
        ln -sf "$TARGET/Contents/Helpers/portconduit" "$HOME/.local/bin/portconduit" || true
        rm -rf "$STAGE_DIR"
        /usr/bin/open "$TARGET"
        """
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/bin/sh")
        proc.arguments = [
            "-c", script, "--",
            String(pid), staged.targetApp, staged.stagedApp, staged.stageDir,
        ]
        proc.standardInput = FileHandle.nullDevice
        proc.standardOutput = FileHandle.nullDevice
        proc.standardError = FileHandle.nullDevice
        try? proc.run()
    }
}
