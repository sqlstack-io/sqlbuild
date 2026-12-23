// The icons of SQLBuild's own selector types, beside the ones every selection field draws.

import DatabaseIcon from '@lucide/svelte/icons/database';
import FlaskIcon from '@lucide/svelte/icons/flask-conical';
import ShieldCheckIcon from '@lucide/svelte/icons/shield-check';
import SproutIcon from '@lucide/svelte/icons/sprout';
import type { SelectorIcons } from '@sqlstack/dagnet-ui/selector-suggest';

export const SELECTOR_ICONS: SelectorIcons = { source: DatabaseIcon, seed: SproutIcon, test: FlaskIcon, audit: ShieldCheckIcon };
