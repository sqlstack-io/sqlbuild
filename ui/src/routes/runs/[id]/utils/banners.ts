// SQLBuild's run banners (@sqlstack/dagnet-ui/run-head/banners.ts): a cancel stops a run by cancelling its running queries.

import type { CancelProgress, RunDetail } from '$lib/api';
import * as shared from '@sqlstack/dagnet-ui/run-head/banners';
import type { Banner } from '../types';

/** What asking a run process to stop does, as a cancel's banner says it. */
export const ASKED = 'running queries were cancelled';

export const cancelWords = (cancel: CancelProgress, now: number): string => shared.cancelWords(cancel, now, ASKED);

/** `cause` is the first error the run recorded, when the person may read its output. */
export const bannersFor = (detail: RunDetail, now: number, cause: string | null = null): Banner[] => shared.bannersFor(detail, now, cause, ASKED);
