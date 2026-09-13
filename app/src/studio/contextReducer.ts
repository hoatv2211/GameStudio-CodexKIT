import type { StudioContextState, AsyncState, FileEntry, ChangeRecord, ResultRecord } from './contextTypes';

export const initialContextState: StudioContextState = { files: { status: 'empty' }, changes: { status: 'empty' }, results: { status: 'empty' } };
export type ContextAction =
  | { type: 'contextReset' }
  | { type: 'filesLoading' } | { type: 'filesReady'; data: FileEntry[] } | { type: 'filesError'; error: string }
  | { type: 'changesLoading' } | { type: 'changesReady'; data: ChangeRecord[] } | { type: 'changesError'; error: string }
  | { type: 'resultsLoading' } | { type: 'resultsReady'; data: ResultRecord[] } | { type: 'resultsError'; error: string };
const readyOrEmpty = <T>(data: T[]): AsyncState<T[]> => data.length ? { status: 'ready', data } : { status: 'empty' };
export function reduceContext(state: StudioContextState, action: ContextAction): StudioContextState {
  switch (action.type) {
    case 'contextReset': return {
      files: { ...initialContextState.files },
      changes: { ...initialContextState.changes },
      results: { ...initialContextState.results },
    };
    case 'filesLoading': return { ...state, files: { status: 'loading' } };
    case 'filesReady': return { ...state, files: readyOrEmpty(action.data) };
    case 'filesError': return { ...state, files: { status: 'error', error: action.error } };
    case 'changesLoading': return { ...state, changes: { status: 'loading' } };
    case 'changesReady': return { ...state, changes: readyOrEmpty(action.data) };
    case 'changesError': return { ...state, changes: { status: 'error', error: action.error } };
    case 'resultsLoading': return { ...state, results: { status: 'loading' } };
    case 'resultsReady': return { ...state, results: readyOrEmpty(action.data) };
    case 'resultsError': return { ...state, results: { status: 'error', error: action.error } };
  }
}
