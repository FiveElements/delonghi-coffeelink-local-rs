import { Center } from '@astryxdesign/core/Center';
import { EmptyState } from '@astryxdesign/core/EmptyState';

interface Props {
    error: { status: number; message: string };
}

export default function Error({ error }: Props) {
    return (
        <Center height="100dvh">
            <EmptyState headingLevel={1} title={`Erreur ${error.status}`} description={error.message} />
        </Center>
    );
}
