import Foundation

/// The words both Apple apps use for GPU acceleration.
public enum GpuCopy {
    public static let title = "GPU acceleration"
    public static let help = "Speeds up searches your graphics chip can help with. Results stay the same."
    public static let retry = "Try Again"
    public static let tag = "GPU"
    public static let introTitle = "Sped up by your GPU"
    public static let introBody = "Results stay the same. You can turn this off under Performance."

    /// The live tag's tooltip and accessibility label.
    public static func tagHelp(_ info: GpuInfo) -> String {
        "\(device(info)) is ruling out seeds that can't match."
    }

    static func device(_ info: GpuInfo) -> String { info.deviceName ?? "Your GPU" }
}

/// The GPU row of the Performance section, worked out from the saved switch,
/// what the machine has, and what the running or latest search reported.
public struct GpuSetting: Equatable, Sendable {
    /// False only for a build without GPU support, which shows no row at all.
    public let isVisible: Bool
    /// False when this machine has no usable GPU: the switch is then disabled
    /// and shown off, while the saved preference stays as it was.
    public let isAvailable: Bool
    /// What the switch shows, which is not always what is saved.
    public let isOn: Bool
    public let statusLine: String?
    public let offersRetry: Bool

    public init(info: GpuInfo, status: GpuStatus, enabled: Bool, isSearching: Bool) {
        let unavailable = info.state == .unavailable ? info.reason
            : status.state == .unavailable ? status.reason : nil
        isVisible = unavailable != .notBuilt
        isAvailable = unavailable == nil
        isOn = enabled && unavailable == nil

        // A search knows more than the last probe: it may have failed since, or
        // be recovering from the failure the probe reported.
        let failure: GpuReason? = switch status.state {
        case .failed: status.reason
        case .starting, .active, .idle: nil
        case .off, .unavailable: info.state == .failed ? info.reason : nil
        }
        let device = GpuCopy.device(info)
        var retry = false
        if unavailable != nil {
            statusLine = "No supported graphics chip found."
        } else if !enabled {
            statusLine = nil
        } else if failure == .checkFailed {
            statusLine = "\(device) gave different results in a check, so searches use the CPU."
        } else if failure != nil {
            statusLine = "Stopped after a graphics driver problem. Searches use the CPU."
            retry = true
        } else if info.state == .unknown {
            statusLine = nil
        } else {
            statusLine = switch (status.state, isSearching) {
            case (.active, true): "\(device) · speeding up this search"
            case (.active, false): "\(device) · sped up the last search"
            case (.idle, true): "\(device) · not used for this search, because it wouldn't be faster"
            case (.idle, false): "\(device) · not used for the last search, because it wouldn't be faster"
            default: device
            }
        }
        offersRetry = retry
    }
}
