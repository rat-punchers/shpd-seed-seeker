import { ArrowSquareOutIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useId, useState } from 'react'
import clusterEngine from '../../generated/cluster-engine.json'
import { HelpForm } from './HelpForm'
import { parseJoinLink } from './join-link'
import { type PrivateTarget, privateTarget } from './private-host'

/** One field for anything another device can print or share. What it holds
 * decides the next step, so a link pasted in the wrong guide still works. */
export function HostLink({
  label,
  placeholder,
  initial = '',
  secret = false,
}: {
  label: string
  placeholder: string
  initial?: string
  secret?: boolean
}) {
  const field = useId()
  const [value, setValue] = useState(initial)
  const target = privateTarget(value)
  const invitation = parseJoinLink(value, location.origin, clusterEngine.wasm)
  return (
    <div className="grid min-w-0 gap-3">
      <label htmlFor={field} className="grid min-w-0 gap-1 font-semibold">
        {label}
        <Input
          id={field}
          // Any link with a fragment carries a credential.
          type={secret || value.includes('#') ? 'password' : 'text'}
          autoComplete="off"
          autoCapitalize="none"
          spellCheck={false}
          placeholder={placeholder}
          value={value}
          onChange={(event) => setValue(event.target.value)}
          className="min-w-0 text-base"
        />
      </label>
      {!value.trim() ? null : typeof invitation !== 'string' ? (
        <HelpForm target={invitation} />
      ) : typeof target === 'string' ? (
        <p role="alert" className="text-warning">
          {target}
        </p>
      ) : target.kind === 'native' ? (
        <HelpForm
          target={{
            endpoint: {
              origin: target.url.origin,
              engine: clusterEngine.native,
              privateHost: true,
            },
          }}
        />
      ) : (
        <OpenHost {...target} onOpen={() => setValue('')} />
      )}
    </div>
  )
}

const actions = {
  control: 'Open control center',
  bun: 'Open controller',
  join: 'Open helper page',
}

function OpenHost({
  kind,
  url,
  onOpen,
}: PrivateTarget & { onOpen: () => void }) {
  if (kind === 'native') return null
  return (
    <>
      <p className="wrap-anywhere">
        Opens <strong>{url.host}</strong> in a new tab. Check that you trust
        this host.
        {kind === 'bun' && ' This replaces the current controller.'}
      </p>
      <Button
        type="button"
        size="lg"
        onClick={() => {
          window.open(url.href, '_blank', 'noopener,noreferrer')
          onOpen()
        }}
      >
        <ArrowSquareOutIcon aria-hidden />
        {actions[kind]}
      </Button>
    </>
  )
}
