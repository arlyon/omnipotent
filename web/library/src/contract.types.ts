// Compile-time checks on feTS resolution, especially recursive refs and tagged unions.
import type { ArticleResponse, LibraryAction, libraryState, readMaps, readStatus, search } from './api.ts';

type Expect<T extends true> = T;
type Equal<A, B> = 0 extends (1 & A) ? false : [A, B] extends [B, A] ? true : false;
type Status = Awaited<ReturnType<typeof readStatus>>;
type Archive = Awaited<ReturnType<typeof readMaps>>[number];
type MapGeneration = Expect<Equal<Archive['generation'], number>>;
type MapCoordinate = Expect<Equal<Archive['bounds'][number], number>>;
type Catalog = Awaited<ReturnType<typeof libraryState>>;
type Flash = NonNullable<Catalog['flash']>;
type TransferPhase = Expect<Equal<NonNullable<Catalog['transfer']>['phase'], 'downloading' | 'verifying' | 'activating' | 'pausing' | 'cancelling'>>;
type ResumeBytes = Expect<Equal<Catalog['available'][number]['staged'], number | null>>;
type ScopedCancel = Expect<{ action: 'cancel' } extends LibraryAction ? false : true>;
type ScopedPause = Expect<{ action: 'pause'; job: number } extends LibraryAction ? true : false>;
type UpdatePolicy = Expect<Equal<Catalog['installed'][number]['auto'], boolean>>;
export type FlashAccounting = Expect<Equal<Pick<Flash, 'total' | 'firmware' | 'reserved'>, { total: number; firmware: number; reserved: number }>>;
type Wifi = Extract<Status['wifi'], { state: 'connected' }>;
type Part = ArticleResponse['parts'][number]['content'];
type Section = Extract<Part, { kind: 'section' }>;
type Signal = Expect<Equal<Wifi['dbm'], number | null>>;
type Title = Expect<Equal<ArticleResponse['title'], string>>;
type LocalLink = Expect<Equal<ArticleResponse['links'][number]['document'], number | undefined>>;
type Nested = Expect<Equal<Section['data']['children'][number]['id'], number>>;
type ResultId = Expect<Equal<Awaited<ReturnType<typeof search>>['hits'][number]['document'], number>>;
// Registering a URL must not require a separately provisioned publisher key.
type UrlOnly = Expect<{ action: 'add'; url: string } extends LibraryAction ? true : false>;
type ValidDownload = Expect<{ action: 'download'; id: string; publisher: string } extends LibraryAction ? true : false>;
type RequiresPublisher = Expect<{ action: 'download'; id: string } extends LibraryAction ? false : true>;
