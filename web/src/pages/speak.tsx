import { createFileRoute } from '@tanstack/react-router';
import { SpeakPage } from '../features/speak/SpeakPage';

export const Route = createFileRoute('/speak')({ component: SpeakPage });
