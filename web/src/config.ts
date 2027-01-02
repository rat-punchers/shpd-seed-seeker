// Vite runs the document plugin in Node and bundles the same config for the browser.
export function appConfig(base = '/') {
  // Users' saved data lives under this prefix; renaming it would lose that data.
  const STORAGE_PREFIX =
    base === '/' ? 'seed-seeker-v2-' : `seed-seeker-v2-${base}-`
  const APP_NAME = 'Seed Seeker'

  return Object.freeze({
    base,
    appName: APP_NAME,
    siteOrigin: 'https://seedseeker.nerdcoder.xyz',
    routes: Object.freeze({
      home: base,
      analyze: `${base}analyze`,
      find: `${base}find`,
      advanced: `${base}find/advanced`,
      community: `${base}community`,
      settings: `${base}settings`,
    }),
    screenTitles: Object.freeze({
      analyze: `Analyze a Seed · ${APP_NAME}`,
      find: `Find Seeds · ${APP_NAME}`,
      advanced: `Advanced Seed Search · ${APP_NAME}`,
      community: `Community · ${APP_NAME}`,
      settings: `Settings · ${APP_NAME}`,
    }),
    socialImage: '/social-card.png',
    storagePrefix: STORAGE_PREFIX,
    storageKeys: Object.freeze({
      mode: `${STORAGE_PREFIX}mode`,
      theme: `${STORAGE_PREFIX}theme`,
      query: `${STORAGE_PREFIX}query`,
      findView: `${STORAGE_PREFIX}find-view`,
      presets: `${STORAGE_PREFIX}presets`,
      workers: `${STORAGE_PREFIX}workers`,
      gpu: `${STORAGE_PREFIX}gpu`,
      gpuIntroSeen: `${STORAGE_PREFIX}gpu-intro-seen`,
      resultsTabs: `${STORAGE_PREFIX}results-tabs`,
      openSeeds: `${STORAGE_PREFIX}open-seeds`,
      activeSeed: `${STORAGE_PREFIX}active-seed`,
      githubStars: `${STORAGE_PREFIX}github-stars`,
    }),
    links: Object.freeze({
      license: `${base}licenses/COPYING.txt`,
      attribution: `${base}third_party/shattered-pixel-dungeon/ATTRIBUTION.md`,
      github: 'https://github.com/rat-punchers/shpd-seed-seeker',
      githubApi: 'https://api.github.com/repos/rat-punchers/shpd-seed-seeker',
      shpd: 'https://github.com/00-Evan/shattered-pixel-dungeon',
    }),
  })
}
export const CONFIG = appConfig(import.meta.env?.BASE_URL)

export type AppConfig = typeof CONFIG

/** The global the document embed defines; pre-paint scripts read it. */
export const CONFIG_GLOBAL = '__SEED_SEEKER_CONFIG__'

/** The embed, emitted before any other inline script. */
export function configScript(config = CONFIG) {
  return `window.${CONFIG_GLOBAL}=${JSON.stringify(config)};`
}
export const CONFIG_SCRIPT = configScript()
