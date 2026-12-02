//! # Github Issue
//!
//! `github_issue` is a minimal utility to create and update issues within Github.
use octocrab::models::IssueState;
use octocrab::params::LockReason;
use octocrab::params::State;

// allowed operations for github issue interactions
#[derive(Copy, Clone, Debug)]
pub(super) enum Action {
    Create,
    List,
    Read,
    Update,
}

impl From<Action> for String {
    fn from(action: Action) -> Self {
        format!("{action:?}")
    }
}

// errors for github issue interactions; request errors retain the underlying octocrab error so the cause reaches the caller
#[derive(Debug)]
pub(super) enum Error {
    // invalid or missing input values
    Input(&'static str),
    // failed octocrab request, with the attempted operation
    Request {
        operation: &'static str,
        cause: octocrab::Error,
    },
}

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Input(message) => write!(formatter, "{message}"),
            Error::Request { operation, cause } => {
                write!(formatter, "{operation} failed: {cause}")?;
                // octocrab variants like GitHub display only their name, and carry the api message in the source chain
                let mut source = std::error::Error::source(cause);
                while let Some(error) = source {
                    write!(formatter, ": {error}")?;
                    source = error.source();
                }
                Ok(())
            }
        }
    }
}

impl std::error::Error for Error {}

// convert string to IssueState or params::State without trait implementations because not allowed (no impl Into<IssueState> for &str)
fn str_to_issue_state(param: &str) -> Result<IssueState, Error> {
    match param {
        "open" => Ok(IssueState::Open),
        "closed" => Ok(IssueState::Closed),
        "all" => {
            log::error!(
                "'all' was specified for issue state, and this can only be utilized with issue filtering, and not updating"
            );
            Err(Error::Input("the issue state must be either open or closed"))
        }
        &_ => Err(Error::Input("the issue state must be either open or closed")),
    }
}

fn str_to_params_state(param: &str) -> Result<State, Error> {
    match param {
        "open" => Ok(State::Open),
        "closed" => Ok(State::Closed),
        "all" => Ok(State::All),
        &_ => Err(Error::Input("the issue state must be either open, closed, or all")),
    }
}

// struct for general interfacing with module
// the types correspond to octocrab when not advantageous otherwise
#[derive(Eq, PartialEq, Debug)]
pub(super) struct Issue<'issue> {
    // client and issues: OctocrabBuilder and issues::IssueHandler
    pat: Option<&'issue str>,
    owner: &'issue str,
    repo: &'issue str,
    // create and update (octocrab update expects AsRef<str> instead of String and AsRef<[String]> instead of Vec<String>)
    title: Option<&'issue str>,
    body: Option<&'issue str>,
    labels: Option<Vec<String>>,
    // also list in addition to above comment considerations
    assignees: Option<Vec<String>>,
    // list
    creator: Option<&'issue str>,
    // read and update
    number: Option<u64>,
    // update
    comment: Option<&'issue str>,
    lock: Option<bool>,
    // update IssueState and list State
    state: Option<&'issue str>,
    // create, list, and update
    milestone: Option<u64>,
}

impl<'issue> Issue<'issue> {
    /// Constructor for the Config struct. Contains all of the members necessary for instantiating a client and performing an action.
    /// ```
    /// let gh_issue = Issue::new(None, String::from("my_org"), String::from("my_repo"), None, None, None, None, None, Some(100), None, None, None, None);
    /// ```
    pub(super) fn new(
        pat: Option<&'issue str>,
        owner: &'issue str,
        repo: &'issue str,
        title: Option<&'issue str>,
        body: Option<&'issue str>,
        labels: Option<Vec<String>>,
        assignees: Option<Vec<String>>,
        creator: Option<&'issue str>,
        number: Option<u64>,
        comment: Option<&'issue str>,
        lock: Option<bool>,
        state: Option<&'issue str>,
        milestone: Option<u64>,
    ) -> Self {
        // return instantiated github issue
        Self {
            pat,
            owner,
            repo,
            title,
            body,
            labels,
            assignees,
            creator,
            number,
            comment,
            lock,
            state,
            milestone,
        }
    }

    /// Instantiate a reusable Octocrab issues object with input authentication, and an input owner and repo.
    /// ```
    /// let issue = gh_issue.main(Action::Read).await?;
    /// ```
    pub(super) async fn main(
        &self,
        action: Action,
    ) -> Result<octocrab::models::issues::Issue, Error> {
        // instantiate client and issues
        let client = match &self.pat {
            Some(pat) => octocrab::Octocrab::builder()
                .personal_token(*pat)
                .build()
                .unwrap_or_else(|_| {
                    log::warn!("could not authenticate client with Personal Access Token");
                    log::warn!("will continue with unauthenticated client");
                    octocrab::Octocrab::default()
                }),
            None => octocrab::Octocrab::default(),
        };
        log::debug!("built octocrab client");
        let issues = client.issues(self.owner, self.repo);
        log::debug!("built octocrab issues");
        // execute action and assign returned issue
        let issue = match action {
            // create an issue
            Action::Create => self.create(issues).await?,
            // list issues and filter to one issue
            Action::List => self.list(issues).await?,
            // read an issue state
            Action::Read => self.read(issues).await?,
            // update an issue
            Action::Update => self.update(issues).await?,
        };
        log::debug!("issue interfacing completed");

        Ok(issue)
    }

    // create a github issue according to configuration
    async fn create<'octo>(
        &self,
        issues: octocrab::issues::IssueHandler<'octo>,
    ) -> Result<octocrab::models::issues::Issue, Error> {
        // warn if update parameters were specified
        if self.comment.is_some() || self.lock.is_some() || self.state.is_some() {
            log::warn!(
                "comment, lock, and/or state parameters were specified for the issue creation, and these will be ignored"
            );
        }
        // validate a title was specified
        match self.title {
            // title specified
            Some(title) => {
                // build the issue
                // createissuebuilder milestone type is impl Into<Option<u64>> so we can build it immediately
                let mut issue = issues.create(title);
                // ... with optional parameters
                if let Some(body) = self.body {
                    issue = issue.body(body);
                }
                if let Some(labels) = &self.labels {
                    issue = issue.labels(labels.clone());
                }
                if let Some(assignees) = &self.assignees {
                    issue = issue.assignees(assignees.clone());
                }
                if let Some(milestone) = self.milestone {
                    issue = issue.milestone(milestone);
                }

                log::debug!("creating issue");
                // send and await the issue
                match issue.send().await {
                    // return created issue
                    Ok(issue) => Ok(issue),
                    // issue could not be created
                    Err(error) => {
                        log::error!("the issue could not be created");
                        Err(Error::Request {
                            operation: "create issue",
                            cause: error,
                        })
                    }
                }
            }
            // title unspecified
            None => {
                log::error!("a title was not specified, and so an issue could not be created");
                Err(Error::Input("title unspecified"))
            }
        }
    }

    // read a github issue according to configuration
    async fn read<'octo>(
        &self,
        issues: octocrab::issues::IssueHandler<'octo>,
    ) -> Result<octocrab::models::issues::Issue, Error> {
        // validate an issue number was specified
        match self.number {
            // issue number specified
            Some(number) => {
                log::debug!("reading issue");
                // retrieve the issue with the handler
                match issues.get(number).await {
                    Ok(issue) => Ok(issue),
                    // issue number probably does not exist, or some other error
                    Err(error) => {
                        log::error!(
                            "the issue number {number} could not be retrieved from the repository"
                        );
                        Err(Error::Request {
                            operation: "read issue",
                            cause: error,
                        })
                    }
                }
            }
            // issue number unspecified
            None => {
                log::error!(
                    "an issue number was not specified, and so its state cannot be retrieved"
                );
                Err(Error::Input("issue number unspecified"))
            }
        }
    }

    // list github issues according to configuration
    async fn list<'octo>(
        &self,
        issues: octocrab::issues::IssueHandler<'octo>,
    ) -> Result<octocrab::models::issues::Issue, Error> {
        // build the issue pages
        let mut issue_page = issues.list();
        // ... with optional parameters
        if let Some(creator) = &self.creator {
            issue_page = issue_page.creator(*creator);
        }
        let params_state = match self.state {
            Some(state) => str_to_params_state(state)?,
            None => State::All,
        };
        issue_page = issue_page.state(params_state);
        if let Some(milestone) = self.milestone {
            issue_page = issue_page.milestone(milestone);
        }
        if let Some(assignees) = &self.assignees {
            // assert only one assignee in assignees
            let num_assignees = assignees.len();
            if num_assignees != 1 {
                log::error!("list action attempted with other than one assignee: {num_assignees}");
                log::error!(
                    "this is an error with custom resource frontend and backend interfacing, and should be reported"
                );
                return Err(Error::Input("multiple assignees and list action"));
            }
            // assign value of only assignee and use for assignee filter
            let assignee = &assignees[0][..];
            issue_page = issue_page.assignee(assignee);
        }
        if let Some(labels) = &self.labels {
            issue_page = issue_page.labels(labels);
        }

        log::debug!("listing issues");
        // send and await the issue page
        let page = match issue_page.send().await {
            // return issue pages
            Ok(page) => page,
            // issues probably do not exist with given filters, or some other error
            Err(error) => {
                log::error!(
                    "the issues with the given filters could not be retrieved from the repository"
                );
                return Err(Error::Request {
                    operation: "list issues",
                    cause: error,
                });
            }
        };
        // items member is Page<T> into Vec<T> so we can iter
        let vec_issues: Vec<_> = page
            .items
            .into_iter()
            // also filter pull requests from the issues
            .filter(|issue| issue.pull_request.is_none())
            .collect();
        // ensure only one issue exists in octocrab::Page<octocrab::models::issues::Issue>
        match vec_issues.len() {
            1 => Ok(vec_issues[0].clone()),
            _ => {
                let num = vec_issues.len();
                log::error!("expected only one issue to be returned from filtered list");
                log::error!("actual number of issues returned was {num}");
                Err(Error::Input("unexpected number of issues"))
            }
        }
    }

    // update a github issue according to configuration
    async fn update<'octo>(
        &self,
        issues: octocrab::issues::IssueHandler<'octo>,
    ) -> Result<octocrab::models::issues::Issue, Error> {
        // validate an issue number was specified
        match self.number {
            // issue number specified
            Some(number) => {
                // unlock first if specified in case a comment is also specified
                if self.lock == Some(false) {
                    match issues.unlock(number).await {
                        Ok(_) => log::info!("issue number {number} unlocked"),
                        Err(error) => {
                            log::error!("the issue number {number} could not be unlocked");
                            return Err(Error::Request {
                                operation: "unlock issue",
                                cause: error,
                            });
                        }
                    }
                }
                // then create a comment if specified before potentially locking
                if let Some(comment) = self.comment {
                    match issues.create_comment(number, comment).await {
                        Ok(_) => log::info!("comment added to issue number {number}"),
                        Err(error) => {
                            log::error!("a comment could not be added to issue number {number}");
                            return Err(Error::Request {
                                operation: "comment on issue",
                                cause: error,
                            });
                        }
                    }
                }
                // then lock if specified after potentially adding a comment
                if self.lock == Some(true) {
                    match issues.lock(number, LockReason::Resolved).await {
                        Ok(_) => log::info!("issue number {number} locked as Resolved"),
                        Err(error) => {
                            log::error!("the issue number {number} could not be locked");
                            return Err(Error::Request {
                                operation: "lock issue",
                                cause: error,
                            });
                        }
                    }
                }

                // build the issue
                let mut issue = issues.update(number);
                // ... with optional parameters
                if let Some(title) = self.title {
                    issue = issue.title(title);
                }
                if let Some(body) = self.body {
                    issue = issue.body(body);
                }
                if let Some(labels) = &self.labels {
                    issue = issue.labels(labels);
                }
                if let Some(assignees) = &self.assignees {
                    issue = issue.assignees(assignees);
                }
                if let Some(state) = self.state {
                    // convert str state to issue_state
                    let issue_state = str_to_issue_state(state)?;
                    issue = issue.state(issue_state);
                }
                if let Some(milestone) = self.milestone {
                    issue = issue.milestone(milestone);
                }

                log::debug!("updating issue");
                // send and await the issue
                match issue.send().await {
                    // return updated issue
                    Ok(issue) => Ok(issue),
                    // issue number probably does not exist, or some other error
                    Err(error) => {
                        log::error!("the issue number {number} could not be updated");
                        Err(Error::Request {
                            operation: "update issue",
                            cause: error,
                        })
                    }
                }
            }
            // issue number unspecified
            None => {
                log::error!(
                    "an issue number was not specified, and so an issue could not be updated"
                );
                Err(Error::Input("issue number unspecified"))
            }
        }
    }
}

#[cfg(test)]
mod tests;
