import { Icon } from "./icon";
import { menuIcons, type MenuLink } from "./menu-links";

/** Icon tile, title and one line of text. The same in flyouts and sheets. */
export function MenuLinkContent({ link }: { link: MenuLink }) {
  return (
    <>
      <span className="flex size-10 shrink-0 items-center justify-center rounded-xl border bg-muted">
        <Icon icon={menuIcons[link.id]} className="text-foreground" />
      </span>
      <span className="min-w-0">
        <span className="block text-sm font-medium">{link.title}</span>
        <span className="mt-0.5 block text-sm leading-snug text-muted-foreground">{link.body}</span>
      </span>
    </>
  );
}
