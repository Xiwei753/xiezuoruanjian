export const CHAPTER_SAVED_EVENT_ID: number = 1003

/** Directory metadata from a confirmed Core save; contains no chapter text. */
export interface ChapterSavedEvent {
  projectId: string
  volumeId: string
  chapterId: string
  wordCount: number
  updatedAt: string
}
