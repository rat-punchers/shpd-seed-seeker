/** The fire is decorative. Its two sprite strips run entirely in CSS. */
export function Brazier() {
  return (
    <span aria-hidden className="brazier">
      <span className="green-fire" />
    </span>
  )
}

export function WorkspaceHeading({
  title,
  description,
}: {
  title: string
  description: string
}) {
  return (
    <header className="workbench-title">
      <Brazier />
      <div className="relative">
        <h2 className="font-pixel">{title}</h2>
        <p className="mt-1 hidden text-base sm:block">{description}</p>
      </div>
      <Brazier />
    </header>
  )
}
