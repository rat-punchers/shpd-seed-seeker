// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material.icons.filled.Share
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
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
    origin: String = CommunityLobby.DEFAULT_ORIGIN,
    fetchLobby: suspend (String) -> Result<List<PublicSearchListing>> = { base ->
        withContext(Dispatchers.IO) { CommunityLobby.fetch(base) }
    },
    manageLifecycle: Boolean = true,
) {
    val scope = rememberCoroutineScope()
    val listState = rememberLazyListState()
    val status = helperSession.status
    var listings by remember { mutableStateOf<List<PublicSearchListing>>(emptyList()) }
    var loading by remember { mutableStateOf(true) }
    var refreshing by remember { mutableStateOf(false) }
    var loadError by remember { mutableStateOf<String?>(null) }
    val pendingLink = remember { PendingShareLink() }
    var showQrScanner by remember { mutableStateOf(false) }

    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { pendingLink.clear() }
    DisposableEffect(Unit) { onDispose { pendingLink.clear() } }
    LaunchedEffect(status.helping, status.state, controllerActive) {
        if (status.helping || status.state == HelperState.ERROR || controllerActive) pendingLink.clear()
    }

    suspend fun refresh() {
        refreshing = true
        fetchLobby(origin).onSuccess {
            listings = it
            loadError = null
        }.onFailure { failure ->
            loadError = failure.message ?: "Could not load active public searches."
        }
        loading = false
        refreshing = false
    }

    if (manageLifecycle) {
        val serviceActive = helperSession.serviceActive
        LaunchedEffect(helperSession, status.helping, serviceActive) {
            while (helperSession.status.helping && !helperSession.serviceActive) {
                delay(1_000)
                if (helperSession.status.helping && !helperSession.serviceActive) helperSession.poll()
            }
        }
    }
    LaunchedEffect(origin, status.helping) {
        if (status.helping) return@LaunchedEffect
        while (true) {
            refresh()
            delay(LOBBY_POLL_MILLIS)
        }
    }

    val canJoin = !isSearching && !controllerActive && helperSession.validName && helperSession.capacity in 1..helperSession.ceiling

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = { Text("Community", fontWeight = FontWeight.ExtraBold, maxLines = 1, softWrap = false) },
                actions = {
                    if (!status.helping) {
                        FilledTonalButton(
                            onClick = { showQrScanner = true },
                            shapes = ButtonDefaults.shapes(),
                            contentPadding = PaddingValues(horizontal = 12.dp),
                            modifier = Modifier.height(36.dp),
                        ) { Text("Scan QR") }
                    }
                    IconButton(
                        onClick = { scope.launch { refresh() } },
                        enabled = !status.helping && !refreshing,
                        shapes = IconButtonDefaults.shapes(),
                    ) { Icon(Icons.Filled.Refresh, contentDescription = "Refresh") }
                    IconButton(onClick = onOpenEnvironments, shapes = IconButtonDefaults.shapes()) {
                        Icon(Icons.Filled.Share, contentDescription = "Environments")
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
            )
        },
    ) { scaffoldPadding ->
        Box(Modifier.fillMaxSize().padding(scaffoldPadding), contentAlignment = Alignment.TopCenter) {
            LazyColumn(
                state = listState,
                modifier = Modifier.fillMaxSize().widthIn(max = 680.dp),
                contentPadding = PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                if (status.helping) {
                    item(key = "active-helper") { ActiveHelperCard(helperSession) }
                    item(key = "stop-helping") {
                        FilledTonalButton(
                            onClick = { pendingLink.clear(); helperSession.stop() },
                            shapes = ButtonDefaults.shapes(),
                            modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
                        ) { Text("Stop helping", style = MaterialTheme.typography.titleMedium) }
                    }
                } else {
                    pendingLink.origin?.let { pendingOrigin ->
                        item(key = "pending-share-link") {
                            PendingShareLinkCard(
                                origin = pendingOrigin,
                                canJoin = canJoin,
                                onConnect = {
                                    val link = pendingLink.take() ?: return@PendingShareLinkCard
                                    helperSession.join(link, helperSession.name, helperSession.capacity)
                                },
                                onCancel = pendingLink::clear,
                            )
                        }
                    }
                    item(key = "intro") { CommunityIntroCard() }
                    if (controllerActive) {
                        item(key = "controller-active-notice") {
                            CommunityNoticeCard(
                                "Disconnect from your cluster controller in Environments before helping a community hunt.",
                                error = false,
                            )
                        }
                    } else if (isSearching) {
                        item(key = "local-search-notice") {
                            CommunityNoticeCard("Stop the local search in Finder before helping a community hunt.", error = false)
                        }
                    }
                    status.error?.let { errorText ->
                        item(key = "helper-error") { CommunityNoticeCard(errorText, error = true) }
                    }
                    listings.firstOrNull()?.let { top ->
                        item(key = "auto-join") {
                            Button(
                                onClick = {
                                    pendingLink.clear()
                                    helperSession.join(CommunityLobby.joinLink(origin, top), helperSession.name, helperSession.capacity)
                                },
                                enabled = canJoin,
                                shapes = ButtonDefaults.shapes(),
                                modifier = Modifier.fillMaxWidth().heightIn(min = 52.dp),
                            ) {
                                Icon(Icons.Filled.PlayArrow, contentDescription = null)
                                Spacer(Modifier.width(8.dp))
                                Text(
                                    "Auto-join · ${top.title}",
                                    style = MaterialTheme.typography.titleMedium,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                    item(key = "helper-controls") { HelperControlsCard(helperSession) }
                    item(key = "lobby-header") {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                            Text("Active public searches", Modifier.weight(1f), style = MaterialTheme.typography.titleMedium)
                            if (refreshing && !loading) {
                                Text("Updating…", style = MaterialTheme.typography.labelMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
                            }
                        }
                    }
                    loadError?.let { errorText ->
                        item(key = "lobby-error") {
                            CommunityNoticeCard(errorText, error = true, onRetry = { scope.launch { refresh() } })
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
                        item(key = "lobby-empty") { EmptyLobbyCard() }
                    } else {
                        items(listings, key = { it.room }) { listing ->
                            PublicSearchCard(
                                listing = listing,
                                canJoin = canJoin,
                                onHelp = {
                                    pendingLink.clear()
                                    helperSession.join(CommunityLobby.joinLink(origin, listing), helperSession.name, helperSession.capacity)
                                },
                            )
                        }
                    }
                    item(key = "share-link") {
                        ShareLinkCard(
                            pendingOrigin = pendingLink.origin,
                            error = pendingLink.error,
                            onPaste = { pasted ->
                                if (pendingLink.set(pasted)) {
                                    scope.launch { listState.animateScrollToItem(0) }
                                }
                            },
                            onScanQr = { showQrScanner = true },
                        )
                    }
                }
            }
        }
    }

    if (showQrScanner) {
        QrScannerSheet(
            onScanned = { scannedLink ->
                showQrScanner = false
                if (pendingLink.set(scannedLink)) {
                    scope.launch { listState.animateScrollToItem(0) }
                }
            },
            onDismiss = { showQrScanner = false },
        )
    }
}
