# Old web address

`shpd-seed-seeker.pages.dev` hosted the original web app. It now redirects every
path to `seedseeker.nerdcoder.xyz`, so shared links keep working; browsers carry
the `#q=…` part across. `/.well-known/assetlinks.json` is still served directly,
because Android does not follow redirects when it verifies App Links.

No workflow deploys this. After changing `public/_redirects`, run from the
repository root:

```sh
cf pages deployments create shpd-seed-seeker --branch main \
  --manifest '{"/.well-known/assetlinks.json":"438378b6cb68cbadf92a3998a628cd5e"}' \
  --redirects @cloudflare-pages/public/_redirects
```

The hash names the copy of `assetlinks.json` that Cloudflare already stores.
If that file changes, upload it with `wrangler pages deploy` instead.
