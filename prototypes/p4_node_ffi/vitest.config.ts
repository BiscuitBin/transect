import { defineConfig } from 'vitest/config'

export default defineConfig({
  test: {
    // Always print measurement stdout even when AI_AGENT / CLAUDECODE is set
    reporters: ['default'],
    silent: false,
  },
})
