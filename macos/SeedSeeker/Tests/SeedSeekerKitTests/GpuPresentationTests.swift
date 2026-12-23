import XCTest
@testable import SeedSeekerKit

/// Every situation of the GPU row, with the exact words the user reads.
final class GpuPresentationTests: XCTestCase {
    private let ready = GpuInfo(state: .ready, deviceName: "Apple M4 Pro", backend: "metal")

    private func setting(_ info: GpuInfo, _ state: GpuState = .off, _ reason: GpuReason = .none,
                         enabled: Bool = true, searching: Bool = true) -> GpuSetting {
        GpuSetting(info: info, status: GpuStatus(state: state, reason: reason), enabled: enabled, isSearching: searching)
    }

    func testFixedCopy() {
        XCTAssertEqual(GpuCopy.title, "GPU acceleration")
        XCTAssertEqual(GpuCopy.help, "Speeds up searches your graphics chip can help with. Results stay the same.")
        XCTAssertEqual(GpuCopy.retry, "Try Again")
        XCTAssertEqual(GpuCopy.tag, "GPU")
        XCTAssertEqual(GpuCopy.introTitle, "Sped up by your GPU")
        XCTAssertEqual(GpuCopy.introBody, "Results stay the same. You can turn this off under Performance.")
        XCTAssertEqual(GpuCopy.tagHelp(ready), "Apple M4 Pro is ruling out seeds that can't match.")
        XCTAssertEqual(GpuCopy.tagHelp(.unknown), "Your GPU is ruling out seeds that can't match.")
    }

    func testOffOrNotYetKnownShowsOnlyTheHelp() {
        for row in [setting(ready, enabled: false), setting(ready, .active, enabled: false),
                    setting(ready, .failed, .deviceLost, enabled: false),
                    setting(.unknown), setting(.unknown, .starting), setting(.unknown, .active)] {
            XCTAssertNil(row.statusLine)
            XCTAssertFalse(row.offersRetry)
            XCTAssertTrue(row.isVisible && row.isAvailable)
        }
        XCTAssertFalse(setting(ready, enabled: false).isOn)
        XCTAssertTrue(setting(.unknown).isOn)
    }

    func testReadyAndStartingNameTheDevice() {
        XCTAssertEqual(setting(ready, searching: false).statusLine, "Apple M4 Pro")
        XCTAssertEqual(setting(ready, .starting).statusLine, "Apple M4 Pro")
        XCTAssertEqual(setting(GpuInfo(state: .ready), .starting).statusLine, "Your GPU")
    }

    func testActiveAndIdleTellThisSearchFromTheLast() {
        XCTAssertEqual(setting(ready, .active).statusLine, "Apple M4 Pro · speeding up this search")
        XCTAssertEqual(setting(ready, .active, searching: false).statusLine, "Apple M4 Pro · sped up the last search")
        for reason in [GpuReason.noFilters, .lowGain, .unknown] {
            XCTAssertEqual(setting(ready, .idle, reason).statusLine,
                           "Apple M4 Pro · not used for this search, because it wouldn't be faster")
            XCTAssertEqual(setting(ready, .idle, reason, searching: false).statusLine,
                           "Apple M4 Pro · not used for the last search, because it wouldn't be faster")
        }
    }

    func testDriverProblemsOfferRetryWhereverTheyAreReported() {
        let line = "Stopped after a graphics driver problem. Searches use the CPU."
        for reason in [GpuReason.initFailed, .deviceLost, .timedOut, .crashedLastRun, .unknown] {
            for row in [setting(ready, .failed, reason), setting(.unknown, .failed, reason, searching: false),
                        setting(GpuInfo(state: .failed, reason: reason), searching: false)] {
                XCTAssertEqual(row.statusLine, line)
                XCTAssertTrue(row.offersRetry)
                XCTAssertTrue(row.isAvailable && row.isOn)
            }
        }
        // A search that recovered is newer news than the probe's failure.
        XCTAssertEqual(setting(GpuInfo(state: .failed, reason: .deviceLost, deviceName: "Apple M4 Pro"), .active).statusLine,
                       "Apple M4 Pro · speeding up this search")
    }

    func testFailedCheckNamesTheDeviceAndCannotBeRetried() {
        let info = GpuInfo(state: .failed, reason: .checkFailed, deviceName: "Apple M4 Pro")
        for row in [setting(info, searching: false), setting(ready, .failed, .checkFailed)] {
            XCTAssertEqual(row.statusLine, "Apple M4 Pro gave different results in a check, so searches use the CPU.")
            XCTAssertFalse(row.offersRetry)
            XCTAssertTrue(row.isAvailable)
        }
        XCTAssertEqual(setting(GpuInfo(state: .failed, reason: .checkFailed)).statusLine,
                       "Your GPU gave different results in a check, so searches use the CPU.")
    }

    func testUnavailableDisablesTheSwitchAndNotBuiltHidesTheRow() {
        for reason in [GpuReason.noAdapter, .softwareOnly, .unknown] {
            for row in [setting(GpuInfo(state: .unavailable, reason: reason)), setting(.unknown, .unavailable, reason)] {
                XCTAssertEqual(row.statusLine, "No supported graphics chip found.")
                XCTAssertFalse(row.isAvailable)
                XCTAssertFalse(row.isOn, "shown off, although the preference is on")
                XCTAssertTrue(row.isVisible)
                XCTAssertFalse(row.offersRetry)
            }
        }
        XCTAssertFalse(setting(GpuInfo(state: .unavailable, reason: .notBuilt)).isVisible)
        XCTAssertFalse(setting(.unknown, .unavailable, .notBuilt).isVisible)
    }
}
