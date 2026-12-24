import { makeStyles, Subtitle2, Text, tokens } from '@fluentui/react-components';
import { useWords } from '../language/LanguageContext.tsx';
import { usePerson } from '../signin/SignInContext.ts';
import { CopyButton } from '../ui/CopyButton.tsx';
import { EmptyNote } from '../ui/EmptyNote.tsx';
import { Page } from '../ui/Page.tsx';
import { useLayoutStyles } from '../ui/useLayoutStyles.ts';

const useStyles = makeStyles({
    box: {
        display: 'flex',
        alignItems: 'center',
        gap: '8px',
        padding: '6px 6px 6px 12px',
        backgroundColor: tokens.colorNeutralBackground1,
        border: `1px solid ${tokens.colorNeutralStroke1}`,
        borderRadius: tokens.borderRadiusMedium,
    },
    text: { flex: '1 1 0', minWidth: 0, overflowWrap: 'anywhere', fontFamily: tokens.fontFamilyMonospace },
});

function Copied({ title, text }: { title: string; text: string }) {
    const styles = useStyles();
    const { texts } = useWords();
    return (
        <section className={useLayoutStyles().column}>
            <Subtitle2 as="h2">{title}</Subtitle2>
            <div className={styles.box}>
                <code className={styles.text}>{text}</code>
                <CopyButton appearance="subtle" text={text} label={texts.common.copy} />
            </div>
        </section>
    );
}

/** How the agent on somebody's own computer gets to their artifacts. */
export function ConnectPage() {
    const layout = useLayoutStyles();
    const { texts } = useWords();
    const { hasMcp } = usePerson();
    const { connect } = texts;
    const address = `${window.location.origin}/mcp`;
    return (
        <Page title={connect.title} isNarrow>
            {hasMcp ? (
                <>
                    <Text>{connect.text}</Text>
                    <Copied title={connect.address} text={address} />
                    <Copied title={connect.claude} text={`claude mcp add --transport http lighttable ${address}`} />
                    <Text className={layout.quiet}>{connect.hint}</Text>
                </>
            ) : (
                <EmptyNote>{connect.off}</EmptyNote>
            )}
        </Page>
    );
}
