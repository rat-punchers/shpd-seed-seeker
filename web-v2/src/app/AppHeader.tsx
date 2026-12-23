import {
  BinocularsIcon,
  GithubLogoIcon,
  MagnifyingGlassIcon,
  SpinnerGapIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { TabsList, TabsTrigger } from '@seed-seeker/design/ui/tabs'
import { CONFIG } from '../config'
import { SHPD_VERSION } from '../engine/constants'
import { useSearchRunning } from '../features/search/use-search-running'
import { useMediaQuery } from '../shared/ui/use-media-query'
import { Guide } from './Guide'
import {
  DESKTOP_HEADER_MEDIA,
  formatStarCount,
  githubStarLabel,
  useGitHubStars,
} from './github-stars'
import { ThemeToggle } from './ThemeToggle'
import { preloadWorkspace } from './workspaces'

const modeClass =
  'h-11 gap-2.5 px-6 font-pixel text-px-1 font-normal hover:bg-white/5 after:h-[3px]! focus-visible:ring-inset sm:h-full sm:min-w-32 [&_svg]:size-5'

export function AppHeader() {
  const searching = useSearchRunning()
  const desktop = useMediaQuery(DESKTOP_HEADER_MEDIA)
  const stars = useGitHubStars(desktop)
  const starLabel = githubStarLabel(stars)
  return (
    <header className="masthead relative z-30 lg:sticky lg:top-0">
      <div className="mx-auto grid w-full max-w-[76rem] grid-cols-[1fr_auto] items-center gap-x-2 px-3 min-[360px]:px-4 sm:h-16 sm:grid-cols-[1fr_auto_auto] md:grid-cols-[1fr_auto_1fr] lg:px-6">
        <div className="flex items-center gap-2 py-2 min-[360px]:gap-3 sm:py-0">
          <img
            src="/favicon.svg"
            alt=""
            width={40}
            height={40}
            className="masthead-logo pixelated size-8 shrink-0 sm:size-10"
          />
          <div>
            <h1 className="font-pixel text-px-1">{CONFIG.appName}</h1>
            <p className="text-xs leading-4 text-muted-foreground max-[360px]:text-[11px]">
              Shattered Pixel Dungeon v{SHPD_VERSION}
            </p>
          </div>
        </div>
        <TabsList
          variant="line"
          aria-label="Mode"
          className="col-span-2 row-start-2 -mx-3 min-[360px]:-mx-4 h-auto! w-auto gap-0 self-stretch border-0 sm:col-span-1 sm:col-start-2 sm:row-start-1 sm:mx-0"
        >
          <TabsTrigger
            value="find"
            onPointerEnter={() => void preloadWorkspace('find')}
            onFocus={() => void preloadWorkspace('find')}
            className={modeClass}
          >
            {searching ? (
              <SpinnerGapIcon
                aria-hidden
                className="animate-spin"
                data-testid="find-searching"
              />
            ) : (
              <BinocularsIcon aria-hidden weight="duotone" />
            )}
            Find
            {searching ? <span className="sr-only"> (searching)</span> : null}
          </TabsTrigger>
          <TabsTrigger
            value="analyze"
            className={modeClass}
            onPointerEnter={() => void preloadWorkspace('analyze')}
            onFocus={() => void preloadWorkspace('analyze')}
          >
            <MagnifyingGlassIcon aria-hidden weight="duotone" />
            Analyze
          </TabsTrigger>
        </TabsList>
        <div className="flex items-center justify-end gap-1 sm:gap-3">
          <Guide />
          <Button
            asChild
            variant="ghost"
            className="relative h-10 gap-2 px-2 hover:bg-white/10 hover:text-white lg:px-3"
          >
            <a
              href={CONFIG.links.github}
              target="_blank"
              rel="noopener noreferrer"
              aria-label={starLabel}
              title={starLabel}
            >
              <GithubLogoIcon aria-hidden className="size-5 lg:hidden" />
              <picture
                aria-hidden
                className="pointer-events-none relative size-3 shrink-0 max-lg:absolute max-lg:right-0.5 max-lg:top-1 max-lg:drop-shadow-[0_1px_1px_#070c08] lg:size-5"
              >
                <source
                  media="(prefers-reduced-motion: no-preference)"
                  type="image/webp"
                  srcSet={`${CONFIG.base}github-star.webp 1x, ${CONFIG.base}github-star@2x.webp 2x`}
                />
                {/* The transparent margin leaves room for the rendered light. */}
                <img
                  src={`${CONFIG.base}github-star.png`}
                  srcSet={`${CONFIG.base}github-star@2x.png 2x`}
                  alt=""
                  width={30}
                  height={30}
                  className="absolute -inset-1/4 size-[150%] max-w-none"
                />
              </picture>
              <span className="hidden lg:inline">Star on GitHub</span>
              {stars !== null ? (
                <span
                  data-slot="github-star-count"
                  className="hidden h-5.5 min-w-6 items-center justify-center rounded-sm border border-white/15 bg-black/35 px-1.5 font-mono text-xs font-semibold tabular-nums text-[#f3da8e] shadow-[inset_0_1px_0_#070c08] lg:inline-flex"
                >
                  {formatStarCount(stars)}
                </span>
              ) : null}
            </a>
          </Button>
          <ThemeToggle className="size-10 border-transparent bg-transparent hover:bg-white/10" />
        </div>
      </div>
    </header>
  )
}
