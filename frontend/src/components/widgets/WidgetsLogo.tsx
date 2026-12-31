/** The icon of Smooth, which the widgets are made from (frontend/public/widgets-logo.png). */
export function WidgetsLogo({ size = 16, className = '' }: { size?: number; className?: string }) {
  return <img src="/widgets-logo.png" alt="" width={size} height={size} className={`shrink-0 select-none ${className}`} draggable={false} aria-hidden />;
}
