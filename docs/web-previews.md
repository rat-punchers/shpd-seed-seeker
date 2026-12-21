# Pull request previews

In **Settings → Pages**, choose **GitHub Actions** as the source. This
repository's entire Pages site is reserved for previews. Production still
deploys to Cloudflare on release tags.

For same-repository PRs, **Build web preview** builds the app at
`/shpd-seed-seeker/pr-<number>/`. When the build finishes, **Web previews** publishes
all open PRs with available builds and adds a **Preview web app** link above
each description. Closing a PR removes its directory and link. Forks are
excluded because all previews share an origin. Storage keys are scoped by
preview path.

The most recent available build stays live while a build runs or if a new build
fails. Artifacts follow the repository's retention period. After expiry,
the next publication drops the preview. Push a commit to rebuild it.
**Web previews → Run workflow** republishes existing artifacts. To rebuild an
existing PR, run **Build web preview → Run workflow** on main with its number.

To build locally after `bun run build:wasm`, run
`bash scripts/build-web-preview.sh shpd-seed-seeker 229`. The result in
`web-v2/dist-preview/` includes directory indexes for direct navigation.
