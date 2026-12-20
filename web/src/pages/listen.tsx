import { createFileRoute } from '@tanstack/react-router';
import { ListenPage } from '../features/listen/ListenPage';

export const Route = createFileRoute('/listen')({ component: ListenPage });
