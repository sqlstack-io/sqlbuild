// The sizes the graphs draw with, in px: their cards, the boxes around cards, and the space between. The
// layouts, the components and the text fitting on cards all read them from here.

/** A node or folder card. */
export const CARD_WIDTH = 236;
export const CARD_HEIGHT = 61;
/** A member job's card, as wide as a node card. */
export const MEMBER_HEIGHT = 82;

/** A card's border, the padding either side of its status line, and where a folder card's status line starts, past its icon. */
export const CARD_BORDER = 1;
export const STATUS_PADDING = 10;
export const FOLDER_STATUS_INDENT = 32;
/** The room on a node card's status line, and on a folder card's. */
export const STATUS_ROOM = CARD_WIDTH - 2 * CARD_BORDER - 2 * STATUS_PADDING;
export const FOLDER_STATUS_ROOM = CARD_WIDTH - 2 * CARD_BORDER - FOLDER_STATUS_INDENT - STATUS_PADDING;

/** A box's padding around its cards, and its header. */
export const BOX_PAD = 14;
export const BOX_HEADER = 30;
/** Between cards, and around the graph. */
export const CARD_GAP = 24;
export const MARGIN = 24;
