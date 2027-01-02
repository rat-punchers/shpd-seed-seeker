import { ArrowSquareOutIcon } from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import { Input } from '@seed-seeker/design/ui/input'
import { useId, useState } from 'react'
import clusterEngine from '../../generated/cluster-engine.json'
import type { Enrollment } from './entry'
import { HelpForm } from './HelpForm'
import { JoinPage } from './JoinPage'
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
  const [room, setRoom] = useState<Enrollment>()
  const target = privateTarget(value)
  const invitation = parseJoinLink(value, location.origin, clusterEngine.wasm)
  if (room)
    return <JoinPage {...room} embedded onBack={() => setRoom(undefined)} />
  return (
    <div className="grid min-w-0 gap-3">
      <label htmlFor={field} className="grid min-w-0 gap-1 font-semibold">
        {label}
        <Input
          id={field}
          type={secret ? 'password' : 'text'}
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
        <Button
          type="button"
          size="lg"
          onClick={() => {
            setValue('')
            setRoom(invitation)
          }}
        >
          Join this search
        </Button>
      ) : typeof target === 'string' ? (
        <p role="alert" className="text-warning">
          {target}
        </p>
      ) : target.kind === 'native' ? (
        <HelpForm origin={target.url.origin} host={target.url.host} />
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
