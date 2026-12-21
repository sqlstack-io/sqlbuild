/** Whether a signal on `channel` should refresh a view listening to `topics`. */
export function channelMatches(channel: string, topics: readonly string[]): boolean {
	if (channel === 'all') return true;
	return topics.some((topic) => channel === topic || channel.startsWith(`${topic}:`));
}
