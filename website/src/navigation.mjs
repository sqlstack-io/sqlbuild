import sidebarData from './sidebar.json';

// Top-level groups start folded; Starlight opens the one that holds the current page.
export const sidebar = sidebarData.map((group) => ('items' in group ? { ...group, collapsed: true } : group));

export const redirects = {
	"/docs/concepts/rules/overview": "/docs/concepts/rules",
	"/docs/concepts/rules/custom-rules": "/docs/concepts/rules/custom-rules/overview",
	"/docs/concepts/planning/cascade-propagation": "/docs/concepts/planning/replay-decisions",
	"/docs/concepts/enums-and-constants": "/docs/concepts/enums",
	"/docs/integrations/dlt": "/docs/concepts/python-nodes/loaders",
	"/docs/integrations/ingestr": "/docs/concepts/python-nodes/loaders"
};
