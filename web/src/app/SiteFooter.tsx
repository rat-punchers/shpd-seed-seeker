import { CONFIG } from '../config'
import { SHPD_VERSION } from '../engine/constants'
import { setMode } from './store/mode'

const LINK = 'underline-offset-2 hover:text-foreground hover:underline'

/** Version, license and asset credits remain accessible from either workspace. */
export function SiteFooter() {
  return (
    <footer className="text-muted-foreground text-xs">
      <div className="mx-auto flex w-full max-w-[76rem] flex-wrap items-center justify-center gap-x-4 gap-y-2 px-4 py-3 sm:justify-between lg:px-6">
        <a
          href={CONFIG.links.shpd}
          target="_blank"
          rel="noreferrer"
          className={LINK}
        >
          Shattered Pixel Dungeon v{SHPD_VERSION}
        </a>
        <div className="flex flex-wrap items-center justify-center gap-x-4 gap-y-2">
          <a
            href={CONFIG.routes.community}
            className={LINK}
            onClick={(event) => {
              if (
                event.metaKey ||
                event.ctrlKey ||
                event.shiftKey ||
                event.altKey
              )
                return
              event.preventDefault()
              setMode('community')
            }}
          >
            Community
          </a>
          <span>GPL-3.0-or-later</span>
          <a href={CONFIG.links.license} className={LINK}>
            License
          </a>
          <a href={CONFIG.links.attribution} className={LINK}>
            Asset attribution
          </a>
        </div>
      </div>
    </footer>
  )
}
