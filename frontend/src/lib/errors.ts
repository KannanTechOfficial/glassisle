/** What went wrong, in words for the user: without "BridgeError:" or "Error:" in front. */
export function messageOf(error: unknown): string {
  const text = error instanceof Error ? error.message : String(error);
  return text.replace(/^(?:\w*Error:\s*)+/, '').trim() || 'Something went wrong.';
}

/** The user stopped it: nothing failed, so nothing to alarm about. */
export function wasCancelled(error: unknown): boolean {
  return /\bcancell?ed\b/i.test(messageOf(error));
}
