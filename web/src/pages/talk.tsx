import { createFileRoute } from '@tanstack/react-router';
import { TalkPage } from '../features/talk/TalkPage';

export const Route = createFileRoute('/talk')({ component: TalkPage });
