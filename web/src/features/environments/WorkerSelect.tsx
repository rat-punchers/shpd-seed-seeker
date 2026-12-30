import {
  NativeSelect,
  NativeSelectOption,
} from '@seed-seeker/design/ui/native-select'

export function WorkerSelect({
  value,
  max,
  label,
  disabled,
  onChange,
}: {
  value: number
  max: number
  label: string
  disabled?: boolean
  onChange: (workers: number) => void
}) {
  return (
    <NativeSelect
      aria-label={label}
      value={value}
      disabled={disabled}
      onChange={(event) => onChange(Number(event.target.value))}
    >
      {Array.from({ length: max }, (_, index) => (
        <NativeSelectOption key={index + 1} value={index + 1}>
          {index + 1} {index === 0 ? 'worker' : 'workers'}
        </NativeSelectOption>
      ))}
    </NativeSelect>
  )
}
