import {
  CheckIcon,
  CopyIcon,
  EyeIcon,
  EyeSlashIcon,
  KeyIcon,
  UserCircleIcon,
} from '@phosphor-icons/react'
import { Button } from '@seed-seeker/design/ui/button'
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
  DialogTrigger,
} from '@seed-seeker/design/ui/dialog'
import { Input } from '@seed-seeker/design/ui/input'
import { useStore } from '@tanstack/react-store'
import { useState } from 'react'
import { ItemSprite } from '../../shared/ui/ItemSprite'
import { CharacterSprite } from './CharacterSprite'
import { $profile, alias, helperProfile, storeProfile } from './profile'

export function ProfileDialog({ compact = false }: { compact?: boolean }) {
  const profile = useStore($profile)
  const [open, setOpen] = useState(false)
  return (
    <Dialog open={open} onOpenChange={setOpen}>
      <DialogTrigger asChild>
        <Button
          variant="ghost"
          className={
            compact
              ? 'h-auto max-w-full shrink px-1 py-1 text-left whitespace-normal text-primary'
              : 'h-auto min-h-10 max-w-full shrink gap-1.5 px-2 py-1.5 text-left whitespace-normal'
          }
          aria-label="Helper profile"
        >
          <UserCircleIcon className="size-5" weight="duotone" aria-hidden />
          {profile ? alias(profile.id) : compact ? 'Link a profile' : 'Profile'}
        </Button>
      </DialogTrigger>
      <DialogContent className="max-h-[90dvh] grid-cols-[minmax(0,1fr)] overflow-y-auto">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <ItemSprite art={{ cell: 55 }} /> Helper profile
          </DialogTitle>
          <DialogDescription>
            Link your devices under one anonymous name. Your all-time total
            stays public across game updates. You can always help as a guest.
          </DialogDescription>
        </DialogHeader>
        {open && <ProfileSettings />}
      </DialogContent>
    </Dialog>
  )
}

function ProfileSettings() {
  const profile = useStore($profile)
  const [input, setInput] = useState('')
  const [visible, setVisible] = useState(false)
  const [copied, setCopied] = useState(false)
  const [remove, setRemove] = useState(false)
  const [error, setError] = useState('')
  const [busy, setBusy] = useState(false)

  async function update(action: 'create' | 'link' | 'forget') {
    setBusy(true)
    setError('')
    try {
      storeProfile(
        action === 'forget'
          ? undefined
          : await helperProfile(action === 'create' ? undefined : input)
      )
      setInput('')
      setVisible(false)
      setCopied(false)
      setRemove(false)
    } catch (error) {
      setError(
        error instanceof Error ? error.message : 'Could not save this profile.'
      )
    } finally {
      setBusy(false)
    }
  }
  async function copy(code: string) {
    try {
      await navigator.clipboard.writeText(code)
      setCopied(true)
      setError('')
    } catch {
      setVisible(true)
      setError('Select your code and copy it manually.')
    }
  }

  return (
    <div className="grid min-w-0 gap-4">
      {profile ? (
        <>
          <div className="stone flex items-center gap-3 border bg-card p-3">
            <CharacterSprite id={profile.id} />
            <div className="min-w-0">
              <p className="text-xs text-muted-foreground">Your public name</p>
              <strong className="text-base">{alias(profile.id)}</strong>
            </div>
          </div>
          <div className="grid gap-2">
            <p className="font-semibold">Private recovery code</p>
            <p className="text-muted-foreground">
              Save a copy somewhere safe. Anyone with this code can use your
              name. There’s no email reset.
            </p>
            <code className="wrap-anywhere border bg-background p-3 text-center font-mono select-all">
              {visible ? profile.code : '•••••• · •••••• · ••••••'}
            </code>
            <div className="grid grid-cols-2 gap-2">
              <Button variant="outline" onClick={() => setVisible(!visible)}>
                {visible ? <EyeSlashIcon /> : <EyeIcon />}
                {visible ? 'Hide' : 'Reveal'}
              </Button>
              <Button onClick={() => void copy(profile.code)}>
                {copied ? <CheckIcon /> : <CopyIcon />}
                {copied ? 'Copied' : 'Copy code'}
              </Button>
            </div>
            <p className="text-muted-foreground">
              On another device, open Community → Profile and enter this code.
            </p>
          </div>
          {remove ? (
            <div className="grid gap-2 border-t pt-3">
              <p>
                Have you saved the code? You’ll need it to use this name again.
                Your all-time score stays public.
              </p>
              <div className="flex gap-2">
                <Button variant="outline" onClick={() => setRemove(false)}>
                  Cancel
                </Button>
                <Button
                  variant="destructive"
                  disabled={busy}
                  onClick={() => void update('forget')}
                >
                  Remove profile
                </Button>
              </div>
            </div>
          ) : (
            <Button variant="ghost" onClick={() => setRemove(true)}>
              Forget on this device
            </Button>
          )}
        </>
      ) : (
        <>
          <p>
            We’ll generate a name and a private code in this browser. Save the
            code to link another device. No email or password needed.
          </p>
          <Button
            size="lg"
            disabled={busy}
            onClick={() => void update('create')}
          >
            <KeyIcon /> Create anonymous profile
          </Button>
          <form
            className="grid gap-2 border-t pt-4"
            onSubmit={(event) => {
              event.preventDefault()
              void update('link')
            }}
          >
            <label className="font-semibold" htmlFor="profile-code">
              Already have a private code?
            </label>
            <Input
              id="profile-code"
              type="password"
              value={input}
              onChange={(e) => setInput(e.target.value)}
              autoComplete="off"
              placeholder="Paste your recovery code"
              className="text-base"
            />
            <Button variant="outline" disabled={!input.trim() || busy}>
              Link this device
            </Button>
          </form>
        </>
      )}
      {error && (
        <p role="alert" className="text-warning">
          {error}
        </p>
      )}
    </div>
  )
}
