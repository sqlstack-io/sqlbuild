export type BannerTone = 'info' | 'warn' | 'error';
export type BannerPart = { text: string; href?: string };
/** `help` is how to fix it, on its own line; `facts` the supporting facts, such as an error code, under it. */
export type Banner = { key: string; tone: BannerTone; title: string; body: BannerPart[]; help?: string; facts?: string; detail?: string };
