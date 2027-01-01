// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

private const val LOBBY_POLL_MILLIS = 15_000L

/** Keeps a parsed share link out of plaintext fields, saved state, and logs. */
internal class PendingShareLink {
    private var link: String? = null
    var origin by mutableStateOf<String?>(null)
        private set
    var error by mutableStateOf<String?>(null)
        private set

    fun set(raw: String?): Boolean {
        val trimmed = raw.orEmpty().trim()
        val parsed = parseJoinLink(trimmed)
        if (parsed == null) {
            link = null
            origin = null
            error = "Paste or scan a valid Seed Seeker helper link."
            return false
        }
        link = trimmed
        origin = parsed
        error = null
        return true
    }

    fun take(): String? = link.also { clear() }

    fun clear() {
        link = null
        origin = null
        error = null
    }
}

@OptIn(ExperimentalMaterial3Api::class, ExperimentalMaterial3ExpressiveApi::class)
@Composable
internal fun CommunityScreen(
    helperSession: HelperSession,
    isSearching: Boolean,
    controllerActive: Boolean = false,
    onOpenEnvironments: () -> Unit,
    guildSession: GuildSession? = null,
    origin: String = CommunityLobby.DEFAULT_ORIGIN,
    fetchLobby: suspend (String) -> Result<List<PublicSearchListing>> = { base ->
        withContext(Dispatchers.IO) { CommunityLobby.fetch(base) }
    },
    manageLifecycle: Boolean = true,
) {
    val scope = rememberCoroutineScope()
    val listState = rememberLazyListState()
    val status = helperSession.status
    val activeGuild = guildSession?.takeIf { it.status.active }
    val busy = status.helping || activeGuild != null
    var showGuildSettings by remember(guildSession, busy) { mutableStateOf(false) }
    var listings by remember { mutableStateOf<List<PublicSearchListing>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var refreshing by remember { mutableStateOf(false) }
    var loadError by remember { mutableStateOf<String?>(null) }
    val pendingLink = remember { PendingShareLink() }
    var showQrScanner by remember { mutableStateOf(false) }
    var showSettings by remember { mutableStateOf(false) }
    var manualRefresh by remember { mutableStateOf(false) }
    var onlyActive by remember { mutableStateOf(false) }
    val visible = if (onlyActive) listings.filter { it.searching } else listings
    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { pendingLink.clear() }
    DisposableEffect(Unit) { onDispose { pendingLink.clear() } }
    LaunchedEffect(busy, status.state, controllerActive) {
        if (busy) {
            showQrScanner = false
            showSettings = false
        }
        if (busy || status.state == HelperState.ERROR || controllerActive) pendingLink.clear()
    }

    suspend fun refresh(manual: Boolean = false) {
        if (refreshing || busy) return
        refreshing = true
        manualRefresh = manual
        try {
            fetchLobby(origin).onSuccess {
                listings = it
                loadError = null
            }.onFailure { failure ->
                loadError = failure.message ?: "Could not load active public searches."
            }
            loading = false
        } finally {
            refreshing = false
            manualRefresh = false
        }
    }

    if (manageLifecycle) {
        if (guildSession != null) GuildLifecycle(guildSession)
        val serviceActive = helperSession.serviceActive
        LaunchedEffect(helperSession, status.helping, serviceActive) {
            while (helperSession.status.helping && !helperSession.serviceActive) {
                delay(1_000)
                if (helperSession.status.helping && !helperSession.serviceActive) helperSession.poll()
            }
        }
    }
    LaunchedEffect(origin, busy) {
        if (busy) return@LaunchedEffect
        while (true) {
            refresh()
            delay(LOBBY_POLL_MILLIS)
        }
    }

    val blocked = when {
        controllerActive -> "Disconnect in Environments before helping."
        isSearching -> "Stop your local search before helping."
        !helperSession.validName -> "Name this device to start helping"
        helperSession.capacity !in 1..helperSession.ceiling -> "Choose a worker limit in Helper settings."
        else -> null
    }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        bottomBar = {
            if (busy) Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), contentAlignment = Alignment.Center) {
                FilledTonalButton(
                    onClick = {
                        pendingLink.clear()
                        if (activeGuild != null) activeGuild.stop() else helperSession.stop()
                    },
                    shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.widthIn(max = 648.dp).fillMaxWidth().heightIn(min = 52.dp),
                ) {
                    Text(if (activeGuild != null) "Stop volunteering" else "Stop helping", style = MaterialTheme.typography.titleMedium)
                }
            }
        },
        topBar = {
            CommunityBar(
                helperSession, busy = busy, onSettings = { showSettings = true }, onEnvironments = onOpenEnvironments,
                onRefresh = { scope.launch { refresh(manual = true) } }, refreshing = refreshing,
            )
        },
    ) { scaffoldPadding ->
        PullToRefreshBox(
            isRefreshing = manualRefresh && !busy,
            onRefresh = { scope.launch { refresh(manual = true) } },
            enabled = !busy,
            modifier = Modifier.fillMaxSize().padding(scaffoldPadding),
            contentAlignment = Alignment.TopCenter,
        ) {
            LazyColumn(
                state = listState,
                modifier = Modifier.widthIn(max = 680.dp).fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 10.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                if (activeGuild != null) {
                    item(key = "active-guild") { ActiveGuildCard(activeGuild) { showGuildSettings = true } }
                } else if (status.helping) {
                    item(key = "active-helper") { ActiveHelperCard(helperSession) }
                } else {
                    item(key = "invitations") {
                        CommunityActions(
                            onPaste = { pendingLink.set(it) },
                            onScan = { pendingLink.clear(); showQrScanner = true },
                            onEnvironments = { pendingLink.clear(); onOpenEnvironments() },
                        )
                    }
                    if (guildSession != null) {
                        item(key = "guild-invite") {
                            GuildInviteCard(
                                session = guildSession,
                                available = !controllerActive && !isSearching,
                                onVolunteer = { guildSession.start(origin) },
                                onSchedule = { showGuildSettings = true },
                            )
                        }
                    }
                    pendingLink.error?.let { message ->
                        item(key = "invalid-invite") { CommunityNoticeCard(message, error = true) }
                    }
                    if (blocked != null) {
                        item(key = "join-unavailable") {
                            if (controllerActive || isSearching) {
                                CommunityNoticeCard(blocked, error = false)
                            } else {
                                TextButton(onClick = { showSettings = true }) { Text(blocked) }
                            }
                        }
                    }
                    status.error?.let { errorText ->
                        item(key = "helper-error") { CommunityNoticeCard(errorText, error = true) }
                    }
                    if (listings.isNotEmpty()) item(key = "lobby-header") {
                        LobbyFilter(onlyActive) { onlyActive = !onlyActive }
                    }
                    loadError?.let { errorText ->
                        item(key = "lobby-error") {
                            CommunityNoticeCard(errorText, error = true, onRetry = { scope.launch { refresh(manual = true) } })
                        }
                    }
                    if (loading && listings.isEmpty()) {
                        item(key = "lobby-loading") {
                            Column(
                                Modifier.fillMaxWidth().padding(vertical = 20.dp),
                                horizontalAlignment = Alignment.CenterHorizontally,
                                verticalArrangement = Arrangement.spacedBy(10.dp),
                            ) {
                                ContainedLoadingIndicator()
                                Text("Loading active searches…", style = MaterialTheme.typography.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    } else if (listings.isEmpty() && loadError == null) {
                        item(key = "lobby-empty") { EmptyLobby(Modifier.fillParentMaxHeight(0.50f)) }
                    } else {
                        if (visible.isEmpty() && onlyActive && listings.isNotEmpty()) item {
                            TextButton(onClick = { onlyActive = false }) { Text("Show waiting searches") }
                        }
                        items(visible, key = { it.room }) { listing ->
                            PublicSearchCard(
                                listing = listing,
                                canJoin = blocked == null,
                                onHelp = {
                                    pendingLink.clear()
                                    helperSession.join(CommunityLobby.joinLink(origin, listing), helperSession.name, helperSession.capacity)
                                },
                            )
                        }
                    }
                }
            }
        }
    }

    if (showGuildSettings && guildSession != null) {
        GuildSettingsSheet(guildSession) { showGuildSettings = false }
    }
    if (!busy) {
        if (showSettings) HelperSettingsSheet(helperSession) { showSettings = false }
        if (showQrScanner) {
            QrScannerSheet(
                onScanned = { link -> showQrScanner = false; pendingLink.set(link) },
                onDismiss = { showQrScanner = false },
            )
        }
        pendingLink.origin?.let { pendingOrigin ->
            JoinInvitationSheet(
                origin = pendingOrigin, blocked = blocked,
                onConnect = { pendingLink.take()?.let { helperSession.join(it, helperSession.name, helperSession.capacity) } },
                onCancel = pendingLink::clear,
            )
        }
    }
}
