import {
  BinocularsIcon,
  GithubLogoIcon,
  MagnifyingGlassIcon,
  UsersThreeIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Spinner } from '@seed-seeker/design/ui/spinner'
import { TabsList, TabsTrigger } from '@seed-seeker/design/ui/tabs'
import { useStore } from '@tanstack/react-store'
import { CONFIG } from '../config'
import { SHPD_VERSION } from '../engine/constants'
import { isNativeHost } from '../engine/native-host'
import { controller } from '../features/environments/controller'
import { useSearchRunning } from '../features/search/use-search-running'
import { useMediaQuery } from '../shared/ui/use-media-query'
import { Guide } from './Guide'
import {
  DESKTOP_HEADER_MEDIA,
  formatStarCount,
  githubStarLabel,
  useGitHubStars,
} from './github-stars'
import { SettingsButton } from './SettingsButton'
import { ThemeToggle } from './ThemeToggle'
import { preloadWorkspace } from './workspaces'

const modeClass =
  'h-11 min-w-0 gap-1 px-1 font-pixel text-px-1 font-normal hover:bg-white/5 after:h-[3px]! focus-visible:ring-inset min-[400px]:gap-1.5 lg:h-full lg:gap-2 lg:px-3 [&_svg]:size-4 min-[400px]:[&_svg]:size-5 max-[370px]:[&_svg]:hidden'

export function AppHeader() {
  const searching = useSearchRunning()
  const cloudOnline = useStore(
    controller,
    (state) => Boolean(state.cloud) && state.status === 'online'
  )
  const desktop = useMediaQuery(DESKTOP_HEADER_MEDIA)
  const stars = useGitHubStars(
    desktop && controller.state.status === 'standalone' && !isNativeHost()
  )
  const starLabel = githubStarLabel(stars)
  return (
    <header className="masthead relative z-30 lg:sticky lg:top-0">
      <div className="mx-auto grid w-full max-w-[76rem] grid-cols-[1fr_auto_1fr] items-center px-2 sm:px-4 lg:h-16 lg:px-6">
        <div className="contents lg:flex lg:items-center lg:gap-3">
          <div className="flex items-center gap-2 py-2 lg:py-0">
            <img
              src="/favicon.svg"
              alt=""
              width={40}
              height={40}
              className="masthead-logo pixelated size-8 shrink-0 sm:size-10"
            />
            <div>
              <h1 className="font-pixel text-px-1">{CONFIG.appName}</h1>
              <p className="whitespace-nowrap text-xs leading-4 text-muted-foreground">
                <a
                  href={CONFIG.links.shpd}
                  target="_blank"
                  rel="noreferrer"
                  className="underline-offset-2 hover:text-foreground hover:underline"
                >
                  <span className="max-[410px]:sr-only lg:max-[1120px]:sr-only">
                    Shattered Pixel Dungeon{' '}
                  </span>
                  <span
                    aria-hidden
                    data-abbreviation="SPD "
                    className="hidden before:content-[attr(data-abbreviation)] max-[410px]:inline lg:max-[1120px]:inline"
                  />
                  v{SHPD_VERSION}
                </a>
              </p>
            </div>
          </div>
          <div className="col-start-1 row-start-1 justify-self-start lg:border-l lg:border-white/20 lg:pl-2">
            <Guide />
          </div>
        </div>
        <TabsList
          variant="line"
          aria-label="Mode"
          className="col-span-3 row-start-2 -mx-2 grid! h-auto! w-auto grid-cols-3 gap-0 self-stretch border-0 sm:-mx-4 lg:col-span-1 lg:col-start-2 lg:row-start-1 lg:mx-0 lg:w-[24rem] min-[1152px]:w-[27rem]"
        >
          <TabsTrigger
            value="find"
            onPointerEnter={() => void preloadWorkspace('find')}
            onFocus={() => void preloadWorkspace('find')}
            className={modeClass}
          >
            {searching ? (
              <Spinner data-testid="find-searching" />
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
          <TabsTrigger
            value="community"
            className={modeClass}
            onPointerEnter={() => void preloadWorkspace('community')}
            onFocus={() => void preloadWorkspace('community')}
          >
            <UsersThreeIcon aria-hidden weight="duotone" />
            Community
            {cloudOnline ? (
              <span
                aria-hidden
                className="absolute top-1.5 right-1.5 size-1.5 rounded-full bg-primary lg:top-3"
                title="Cloud cluster online"
              />
            ) : null}
          </TabsTrigger>
        </TabsList>
        <div className="col-start-3 row-start-1 flex items-center justify-end min-[400px]:gap-1 sm:gap-3">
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
              <span className="hidden lg:inline">Star on GitHub</span>
              <span
                aria-hidden
                data-slot={stars === null ? undefined : 'github-star-count'}
                className="contents items-center gap-1 font-pixel text-px-1 font-normal tabular-nums lg:inline-flex"
              >
                <picture className="pointer-events-none relative size-3 shrink-0 max-lg:absolute max-lg:right-0.5 max-lg:top-1 max-lg:drop-shadow-[0_1px_1px_#070c08] lg:size-5">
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
                {stars !== null && formatStarCount(stars)}
              </span>
            </a>
          </Button>
          <SettingsButton />
          <ThemeToggle className="size-10 border-transparent bg-transparent hover:bg-white/10" />
        </div>
      </div>
    </header>
  )
}
