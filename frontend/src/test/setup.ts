import '@testing-library/jest-dom/vitest';
import { configure } from '@testing-library/react';

// The usual second is too short while other builds run.
configure({ asyncUtilTimeout: 10_000 });
