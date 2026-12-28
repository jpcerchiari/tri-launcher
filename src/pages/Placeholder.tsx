export function Placeholder({ title, text }: { title: string; text: string }) {
  return (
    <div className="grid h-full place-content-center justify-items-center gap-2 text-center">
      <h1 className="text-lg font-semibold">{title}</h1>
      <p className="max-w-sm text-sm text-balance text-muted">{text}</p>
    </div>
  );
}
