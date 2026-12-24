import { Button, Image, makeStyles, tokens } from '@fluentui/react-components';
import { ArrowDownloadRegular } from '@fluentui/react-icons';
import type { ArtifactFile, Sight } from '@this/lighttable-api/types.ts';
import { useWords } from '../language/LanguageContext.tsx';
import { EmptyNote } from '../ui/EmptyNote.tsx';
import { ReportFrame } from './ReportFrame.tsx';
import { downloadAddress, fileAddress, viewerOf } from './viewer.ts';

const useStyles = makeStyles({
    frame: { display: 'block', width: '100%', height: '100%', border: 'none', backgroundColor: '#ffffff' },
    middle: {
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        height: '100%',
        boxSizing: 'border-box',
        padding: '24px',
        overflow: 'auto',
    },
    picture: { maxWidth: '100%', maxHeight: '100%', objectFit: 'contain', boxShadow: tokens.shadow8 },
    note: { display: 'grid', gap: '16px', justifyItems: 'center' },
});

type Props = { title: string; sight: Sight; file: ArtifactFile };

/** One file of a version. */
export function FileView({ title, sight, file }: Props) {
    const styles = useStyles();
    const { texts } = useWords();
    const address = fileAddress(sight.base, file.path);
    const label = texts.artifact.report(title);
    switch (viewerOf(file.media_type)) {
        case 'page':
            return <ReportFrame key={address} className={styles.frame} label={label} address={address} sight={sight} />;
        case 'document':
            // the browser's own viewer runs here, and no script of the file
            return <iframe key={address} className={styles.frame} title={label} src={address} />;
        case 'image':
            return (
                <div className={styles.middle}>
                    <Image className={styles.picture} src={address} alt={file.path} />
                </div>
            );
        case 'video':
            return (
                <div className={styles.middle}>
                    <video className={styles.picture} src={address} controls aria-label={file.path} />
                </div>
            );
        case 'audio':
            return (
                <div className={styles.middle}>
                    <audio src={address} controls aria-label={file.path} />
                </div>
            );
        default:
            return (
                <div className={styles.middle}>
                    <EmptyNote>
                        <div className={styles.note}>
                            {texts.artifact.notShown}
                            <Button
                                as="a"
                                href={downloadAddress(sight.base, file.path)}
                                icon={<ArrowDownloadRegular />}
                            >
                                {texts.artifact.download}
                            </Button>
                        </div>
                    </EmptyNote>
                </div>
            );
    }
}
