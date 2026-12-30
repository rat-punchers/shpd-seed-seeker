// SPDX-License-Identifier: GPL-3.0-or-later
import BackgroundTasks
import SeedSeekerKit
import UIKit

/// Keeps a user-started search attached to iOS's continued-processing activity.
/// When the system cannot grant execution time, the controller drains native
/// workers and saves its checkpoint before suspension instead.
@MainActor
final class BackgroundSearch {
    private static weak var registeredOwner: BackgroundSearch?
    private static var registrationSucceeded: Bool?

    private let controller: SearchController
    private let gpu: GpuController
    private let cluster: ClusterSession?
    private let isInBackground: @MainActor () -> Bool
    private let notifications: NotificationCenter
    private let customSubmit: (@Sendable (String, String, String) async -> Bool)?
    private let pollInterval: Duration
    private let onFinish: (@MainActor (Bool) -> Void)?
    private var backgroundObserver: (any NSObjectProtocol)?
    private let identifierPrefix: String
    private var requestIdentifier: String?
    private var continuedTask: BGContinuedProcessingTask?
    private var submission: Task<Void, Never>?
    private var monitoring: Task<Void, Never>?
    private var graceTask: UIBackgroundTaskIdentifier = .invalid
    private var isForeground = true

    init(controller: SearchController, gpu: GpuController, cluster: ClusterSession? = nil,
         notifications: NotificationCenter = .default,
         isInBackground: @escaping @MainActor () -> Bool = { UIApplication.shared.applicationState == .background },
         submitContinuedTask: (@Sendable (String, String, String) async -> Bool)? = nil,
         pollInterval: Duration = .seconds(1),
         onFinish: (@MainActor (Bool) -> Void)? = nil) {
        self.controller = controller
        self.gpu = gpu
        self.cluster = cluster
        self.notifications = notifications
        self.isInBackground = isInBackground
        self.customSubmit = submitContinuedTask
        self.pollInterval = pollInterval
        self.onFinish = onFinish
        identifierPrefix = (Bundle.main.bundleIdentifier ?? "dev.seedseeker.ios") + ".search."
        register()
        // Metal refuses work from a background app, and iOS may kill the app
        // for it. SwiftUI reports the scene phase from its next view update,
        // which can be after iOS has started counting, so the GPU also stops on
        // UIKit's own notification. Nil queue: it runs before the post returns.
        backgroundObserver = notifications.addObserver(
            forName: UIApplication.didEnterBackgroundNotification, object: nil, queue: nil
        ) { [weak self] _ in
            MainActor.assumeIsolated { self?.suspendForegroundWork() }
        }
    }

    isolated deinit {
        if let backgroundObserver { notifications.removeObserver(backgroundObserver) }
    }

    /// Call after SearchController.start(), while the user is in the app.
    func start() {
        guard controller.isRunning, requestIdentifier == nil, isForeground,
              cluster?.isDistributed != true else { return }
        let submitter: @Sendable (String, String, String) async -> Bool
        if let customSubmit {
            submitter = customSubmit
        } else {
            // BackgroundTasks is unsupported on Simulator.
            #if targetEnvironment(simulator)
            return
            #else
            guard Self.registrationSucceeded == true else { return }
            submitter = Self.submit
            #endif
        }
        let identifier = identifierPrefix + UUID().uuidString
        requestIdentifier = identifier
        let title = progressTitle, subtitle = progressSubtitle
        let usesScheduler = customSubmit == nil
        submission = Task { [weak self] in
            let submitted = await submitter(identifier, title, subtitle)
            guard let self, self.requestIdentifier == identifier else {
                if usesScheduler { BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: identifier) }
                return
            }
            self.submission = nil
            if !submitted {
                self.finish(success: false)
                if !self.isForeground { self.pauseForSuspension() }
            }
        }
        observeSearch(identifier: identifier)
    }

    /// Both the app's Stop button and the system activity's stop control use
    /// the same explicit cancellation, which must not resume automatically.
    func stop() {
        controller.cancel()
        guard let identifier = requestIdentifier else { return }
        if customSubmit == nil { BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: identifier) }
    }

    private func suspendForegroundWork() {
        gpu.suspendForBackground()
        // Disconnect cancels a distributed run. Clear its pending checkpoint
        // so a foreground return cannot silently continue on this device.
        if cluster?.enterBackground() == true { stop() }
    }

    func didEnterBackground() {
        suspendForegroundWork()
        isForeground = false
        guard controller.isRunning, continuedTask == nil else { return }
        finish(success: false)
        pauseForSuspension()
    }

    func didBecomeActive() {
        // The root view's launch task also calls this, and iOS can launch the
        // app straight into the background. Becoming active calls it again.
        if isInBackground() { gpu.suspendForBackground() } else { gpu.resumeFromBackground() }
        isForeground = true
        endGraceTask()
        controller.resumeInterrupted()
        start()
    }

    private func register() {
        #if !targetEnvironment(simulator)
        Self.registeredOwner = self
        guard Self.registrationSucceeded == nil else { return }
        Self.registrationSucceeded = BGTaskScheduler.shared.register(
            forTaskWithIdentifier: identifierPrefix + "*", using: .main
        ) { task in
            // BGTaskScheduler promises this handler runs on the supplied queue.
            MainActor.assumeIsolated {
                guard let continued = task as? BGContinuedProcessingTask,
                      let owner = Self.registeredOwner else {
                    task.setTaskCompleted(success: false)
                    return
                }
                owner.accept(continued)
            }
        }
        #endif
    }

    // Submission must leave the main thread. iOS 27's async API reports
    // every rejection; earlier releases still use the throwing sync submit.
    @concurrent
    private static func submit(identifier: String, title: String, subtitle: String) async -> Bool {
        let request = BGContinuedProcessingTaskRequest(identifier: identifier, title: title, subtitle: subtitle)
        request.strategy = .fail
        if #available(iOS 27.0, *) {
            do {
                try await BGTaskScheduler.shared.submitTaskRequest(request)
                return true
            } catch {
                return false
            }
        }
        do {
            try BGTaskScheduler.shared.submit(request)
            return true
        } catch {
            return false
        }
    }

    private func accept(_ task: BGContinuedProcessingTask) {
        guard task.identifier == requestIdentifier, controller.isRunning else {
            task.setTaskCompleted(success: false)
            return
        }
        continuedTask = task
        task.expirationHandler = { [weak self] in
            Task { @MainActor in self?.expire(identifier: task.identifier) }
        }
        task.progress.isCancellable = true
        task.progress.cancellationHandler = { [weak self] in
            Task { @MainActor in self?.stop() }
        }
        updateProgress(task)
    }

    private func observeSearch(identifier: String) {
        monitoring?.cancel()
        monitoring = Task { [weak self] in
            while !Task.isCancelled {
                guard let self, self.requestIdentifier == identifier else { return }
                guard self.controller.isRunning else {
                    self.finish(success: self.controller.state == .completed)
                    return
                }
                if let task = self.continuedTask { self.updateProgress(task) }
                do { try await Task.sleep(for: self.pollInterval) }
                catch { return }
            }
        }
    }

    private var progressTitle: String {
        controller.refineProgress == nil ? "Searching for seeds" : "Refining seeds"
    }

    private var progressSubtitle: String {
        if let progress = controller.refineProgress {
            return "\(progress.checked) of \(progress.total) saved seeds checked"
        }
        return "\(controller.foundCount) found · \(controller.scannedSeeds) checked"
    }

    private func updateProgress(_ task: BGContinuedProcessingTask) {
        task.updateTitle(progressTitle, subtitle: progressSubtitle)
        if let progress = controller.refineProgress {
            task.progress.totalUnitCount = Int64(max(1, progress.total))
            task.progress.completedUnitCount = Int64(progress.checked)
        } else {
            task.progress.totalUnitCount = max(1, controller.totalSeeds)
            task.progress.completedUnitCount = min(controller.scannedSeeds, task.progress.totalUnitCount)
        }
    }

    private func expire(identifier: String) {
        guard identifier == requestIdentifier, let task = continuedTask else { return }
        let wasCancelled = task.progress.isCancelled
        continuedTask = nil
        task.progress.cancellationHandler = nil
        task.expirationHandler = nil
        finish(success: false)

        // A foreground search does not need a background execution assertion.
        // Releasing an expired assertion must not interrupt that search; an
        // explicit cancellation from the system activity still stops it.
        if isForeground && !wasCancelled {
            task.setTaskCompleted(success: false)
            return
        }

        // In the background, keep the expiring activity until the final atomic
        // checkpoint is on disk. Periodic checkpoints also cover abrupt death.
        if wasCancelled { controller.cancel() }
        else { controller.interrupt() }
        Task { [weak self, controller] in
            await controller.waitUntilSettled()
            task.setTaskCompleted(success: false)
            // The app may have returned while workers were draining. The
            // controller's pending checkpoint is cleared by any explicit Stop,
            // so resumeInterrupted() cannot revive a cancelled search.
            if !wasCancelled, let self, self.isForeground {
                controller.resumeInterrupted()
                self.start()
            }
        }
    }

    private func pauseForSuspension() {
        guard controller.isRunning else { return }
        if graceTask == .invalid {
            graceTask = UIApplication.shared.beginBackgroundTask(withName: "Searching for seeds") { [weak self] in
                Task { @MainActor in self?.endGraceTask() }
            }
        }
        let assertion = graceTask
        controller.interrupt()
        Task { [weak self, controller] in
            await controller.waitUntilSettled()
            guard let self, self.graceTask == assertion else { return }
            self.endGraceTask()
        }
    }

    private func finish(success: Bool) {
        let hadRequest = requestIdentifier != nil || continuedTask != nil
        submission?.cancel(); submission = nil
        monitoring?.cancel(); monitoring = nil
        if let identifier = requestIdentifier, customSubmit == nil {
            BGTaskScheduler.shared.cancel(taskRequestWithIdentifier: identifier)
        }
        requestIdentifier = nil
        if let task = continuedTask {
            task.progress.cancellationHandler = nil
            task.expirationHandler = nil
            if success { task.progress.completedUnitCount = task.progress.totalUnitCount }
            task.setTaskCompleted(success: success)
            continuedTask = nil
        }
        if hadRequest { onFinish?(success) }
    }

    private func endGraceTask() {
        guard graceTask != .invalid else { return }
        let assertion = graceTask
        graceTask = .invalid
        UIApplication.shared.endBackgroundTask(assertion)
    }
}
