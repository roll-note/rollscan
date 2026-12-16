/** A download's size, as a person reads it: "820 KB", "8.2 MB". */
export const fileSize = (bytes: number) =>
	bytes < 1e6 ? `${Math.max(1, Math.round(bytes / 1e3))} KB` : `${(bytes / 1e6).toFixed(1)} MB`;
