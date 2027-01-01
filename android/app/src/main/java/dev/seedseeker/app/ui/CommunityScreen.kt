// SPDX-License-Identifier: GPL-3.0-or-later
package dev.seedseeker.app.ui

import androidx.compose.foundation.layout.*
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.ui.unit.sp
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material.icons.filled.Refresh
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
    var privateHunt by remember { mutableStateOf(false) }
    var onlyActive by remember { mutableStateOf(false) }
    val visible = if (onlyActive) listings.filter { it.searching } else listings
    fun choosePrivate(next: Boolean) {
        if (!next) pendingLink.clear()
        privateHunt = next
    }

    LifecycleEventEffect(Lifecycle.Event.ON_STOP) { pendingLink.clear() }
    DisposableEffect(Unit) { onDispose { pendingLink.clear() } }
    LaunchedEffect(status.helping, status.state, controllerActive) {
        if (status.helping || status.state == HelperState.ERROR || controllerActive) pendingLink.clear()
    }

    suspend fun refresh() {
        if (refreshing || privateHunt || status.helping) return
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
    LaunchedEffect(origin, status.helping, privateHunt) {
        if (status.helping || privateHunt) return@LaunchedEffect
        try {
            while (true) {
                refresh()
                delay(LOBBY_POLL_MILLIS)
            }
        } finally {
            refreshing = false
        }
    }

    val canJoin = !isSearching && !controllerActive && helperSession.validName && helperSession.capacity in 1..helperSession.ceiling

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        bottomBar = {
            if (status.helping) Box(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp), contentAlignment = Alignment.Center) {
                FilledTonalButton(
                    onClick = { pendingLink.clear(); helperSession.stop() }, shapes = ButtonDefaults.shapes(),
                    modifier = Modifier.widthIn(max = 648.dp).fillMaxWidth().heightIn(min = 52.dp),
                ) { Text("Stop helping", style = MaterialTheme.typography.titleMedium) }
            }
        },
        topBar = {
            TopAppBar(
                title = { Text("Community", fontWeight = FontWeight.ExtraBold, maxLines = 1, autoSize = TextAutoSize.StepBased(12.sp, 22.sp)) },
                actions = {
                    if (!status.helping && !privateHunt) IconButton(
                        onClick = { scope.launch { refresh() } }, enabled = !refreshing,
                        shapes = IconButtonDefaults.shapes(),
                    ) { Icon(Icons.Filled.Refresh, contentDescription = "Refresh") }
                    FilledTonalButton(onClick = onOpenEnvironments, shapes = ButtonDefaults.shapes(),
                        contentPadding = PaddingValues(horizontal = 12.dp)) {
                        Text("Environments")
                    }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
            )
        },
    ) { scaffoldPadding ->
        PullToRefreshBox(
            isRefreshing = refreshing && !loading && !privateHunt && !status.helping,
            onRefresh = { scope.launch { refresh() } },
            enabled = !status.helping && !privateHunt,
            modifier = Modifier.fillMaxSize().padding(scaffoldPadding),
            contentAlignment = Alignment.TopCenter,
        ) {
            LazyColumn(
                state = listState,
                modifier = Modifier.widthIn(max = 680.dp).fillMaxSize(),
                contentPadding = PaddingValues(16.dp),
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                if (status.helping) {
                    item(key = "active-helper") { ActiveHelperCard(helperSession) }
                } else {
                    if (!privateHunt) item(key = "intro") { CommunityIntroCard(listings.size, loading, loadError != null) }
                    item(key = "lobby-mode") { CommunityMode(privateHunt, ::choosePrivate) }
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
                    item(key = "helper-controls") { HelperControlsCard(helperSession) }
                    if (privateHunt) {
                        item(key = "share-link") {
                            ShareLinkCard(
                                pendingOrigin = pendingLink.origin, error = pendingLink.error,
                                onPaste = { pasted ->
                                    if (pendingLink.set(pasted)) scope.launch { listState.animateScrollToItem(0) }
                                },
                                onScanQr = { showQrScanner = true },
                            )
                        }
                        return@LazyColumn
                    }
                    visible.firstOrNull()?.let { top ->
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
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                    if (listings.isNotEmpty()) item(key = "lobby-header") {
                        LobbyFilter(onlyActive) { onlyActive = !onlyActive }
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
                        item(key = "lobby-empty") { EmptyLobbyCard { choosePrivate(true) } }
                    } else {
                        if (visible.isEmpty() && onlyActive && listings.isNotEmpty()) item {
                            TextButton(onClick = { onlyActive = false }) { Text("Show waiting searches") }
                        }
                        items(visible, key = { it.room }) { listing ->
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
