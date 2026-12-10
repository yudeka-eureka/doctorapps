/**
 * Checks the DOI and PMID of a citation against the public registries (Crossref, doi.org, PubMed).
 * Only the identifier itself is sent; no question text or document content leaves the app here.
 */

export type VerificationStatus =
  | 'verified' // the identifier exists and its registered title matches the citation
  | 'mismatch' // the identifier exists but belongs to a different publication
  | 'not_found' // no registry knows this identifier
  | 'no_identifier' // the citation carries no DOI or PMID, so nothing can be checked
  | 'error'; // the registry could not be reached

export interface CitationVerification {
  status: VerificationStatus;
  /** Which identifier was checked, e.g. "DOI 10.2337/dc24-S002". */
  checked: string | null;
  /** Title as registered, when the registry returned one. */
  registeredTitle: string | null;
  /** Journal or publisher as registered. */
  registeredSource: string | null;
  /** Link to the registered record. */
  url: string | null;
}

const NO_IDENTIFIER: CitationVerification = {
  status: 'no_identifier',
  checked: null,
  registeredTitle: null,
  registeredSource: null,
  url: null
};

const REQUEST_TIMEOUT_MS = 12_000;
const cache = new Map<string, Promise<CitationVerification>>();

export function extractDoi(raw: string): string | null {
  const match = raw.match(/\b(10\.\d{4,9}\/[^\s"'<>`)\]]+)/i);
  if (!match) return null;
  return match[1].replace(/[.,;:*_]+$/, '');
}

export function extractPmid(raw: string): string | null {
  const match = raw.match(/\bPMID\s*[:#-]?\s*`?(\d{5,9})\b/i);
  return match ? match[1] : null;
}

function significantWords(text: string): string[] {
  return text
    .toLowerCase()
    .replace(/<[^>]+>/g, ' ')
    .replace(/[^a-z0-9\s]/g, ' ')
    .split(/\s+/)
    .filter((word) => word.length >= 4);
}

/** True when most of the registered title's words appear in the citation as written. */
export function titleMatchesCitation(registeredTitle: string, citationText: string): boolean {
  const titleWords = significantWords(registeredTitle);
  if (titleWords.length === 0) return true;
  const citationWords = new Set(significantWords(citationText));
  let hits = 0;
  for (const word of titleWords) {
    if (citationWords.has(word)) hits++;
  }
  return hits / titleWords.length >= 0.5;
}

function stripTags(text: string): string {
  return text.replace(/<[^>]+>/g, '').replace(/\s+/g, ' ').trim();
}

async function fetchJson(url: string): Promise<{ status: number; body: unknown }> {
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), REQUEST_TIMEOUT_MS);
  try {
    const res = await fetch(url, {
      signal: controller.signal,
      credentials: 'omit',
      referrerPolicy: 'no-referrer'
    });
    let body: unknown = null;
    try {
      body = await res.json();
    } catch {
      body = null;
    }
    return { status: res.status, body };
  } finally {
    clearTimeout(timer);
  }
}

async function lookUpDoi(doi: string, citationText: string): Promise<CitationVerification> {
  const checked = `DOI ${doi}`;
  const url = `https://doi.org/${doi}`;

  const crossref = await fetchJson(`https://api.crossref.org/works/${encodeURIComponent(doi)}`);
  if (crossref.status === 200) {
    const message = (crossref.body as { message?: Record<string, unknown> } | null)?.message ?? {};
    const titles = message['title'] as string[] | undefined;
    const containers = message['container-title'] as string[] | undefined;
    const registeredTitle = titles && titles.length > 0 ? stripTags(titles[0]) : null;
    const registeredSource =
      containers && containers.length > 0
        ? containers[0]
        : ((message['publisher'] as string | undefined) ?? null);
    const matches = registeredTitle ? titleMatchesCitation(registeredTitle, citationText) : true;
    return {
      status: matches ? 'verified' : 'mismatch',
      checked,
      registeredTitle,
      registeredSource,
      url
    };
  }

  if (crossref.status === 404) {
    // Not every DOI is registered with Crossref; doi.org knows all registrars.
    const handle = await fetchJson(`https://doi.org/api/handles/${encodeURI(doi)}`);
    const responseCode = (handle.body as { responseCode?: number } | null)?.responseCode;
    if (handle.status === 200 && responseCode === 1) {
      return { status: 'verified', checked, registeredTitle: null, registeredSource: null, url };
    }
    if (handle.status === 404 || responseCode === 100) {
      return {
        status: 'not_found',
        checked,
        registeredTitle: null,
        registeredSource: null,
        url: null
      };
    }
  }

  return { status: 'error', checked, registeredTitle: null, registeredSource: null, url: null };
}

async function lookUpPmid(pmid: string, citationText: string): Promise<CitationVerification> {
  const checked = `PMID ${pmid}`;
  const res = await fetchJson(
    `https://eutils.ncbi.nlm.nih.gov/entrez/eutils/esummary.fcgi?db=pubmed&id=${pmid}&retmode=json`
  );
  if (res.status !== 200) {
    return { status: 'error', checked, registeredTitle: null, registeredSource: null, url: null };
  }
  const record = (res.body as { result?: Record<string, Record<string, unknown>> } | null)
    ?.result?.[pmid];
  if (!record || record['error']) {
    return {
      status: 'not_found',
      checked,
      registeredTitle: null,
      registeredSource: null,
      url: null
    };
  }
  const rawTitle = record['title'] as string | undefined;
  const registeredTitle = rawTitle ? stripTags(rawTitle) : null;
  const registeredSource =
    (record['fulljournalname'] as string | undefined) ??
    (record['source'] as string | undefined) ??
    null;
  const matches = registeredTitle ? titleMatchesCitation(registeredTitle, citationText) : true;
  return {
    status: matches ? 'verified' : 'mismatch',
    checked,
    registeredTitle,
    registeredSource,
    url: `https://pubmed.ncbi.nlm.nih.gov/${pmid}/`
  };
}

/**
 * Verifies one citation. Results are cached per identifier and citation text for the session.
 * A DOI is preferred over a PMID when the citation carries both.
 */
export function verifyCitation(raw: string): Promise<CitationVerification> {
  const doi = extractDoi(raw);
  const pmid = doi ? null : extractPmid(raw);
  if (!doi && !pmid) return Promise.resolve(NO_IDENTIFIER);

  const key = `${doi ?? `pmid:${pmid}`}::${raw}`;
  const cached = cache.get(key);
  if (cached) return cached;

  const pending = (doi ? lookUpDoi(doi, raw) : lookUpPmid(pmid as string, raw)).catch(
    (): CitationVerification => ({
      status: 'error',
      checked: doi ? `DOI ${doi}` : `PMID ${pmid}`,
      registeredTitle: null,
      registeredSource: null,
      url: null
    })
  );
  cache.set(key, pending);
  // A failed lookup may succeed later, so it is not kept.
  void pending.then((result) => {
    if (result.status === 'error') cache.delete(key);
  });
  return pending;
}
