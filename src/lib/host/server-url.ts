export function canonicalPageUrl(
	origin: string,
	pathname: string,
	search: string,
): URL {
	return new URL(`${pathname}${search}`, origin);
}

export function displayUrl(origin: string, url: URL): string {
	if (url.origin === origin) return `${url.pathname}${url.search}${url.hash}`;
	return url.href;
}
