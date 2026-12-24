#[cfg(target_os = "macos")]
mod imp {
    use crate::tree::{
        AXElement,
        properties::{
            cf_type::created_cf_array,
            node_attribute_names::copy_node_attribute_values,
            node_attribute_status::{CHILDREN, attribute_bit},
        },
    };
    use accessibility_sys::{
        kAXErrorAPIDisabled, kAXErrorFailure, kAXErrorInvalidUIElement, kAXErrorSuccess,
    };
    use agent_desktop_core::Deadline;
    use core_foundation::{array::CFArray, base::CFType};

    /// What asking for a batch cost: the requests made and the attributes they
    /// named between them.
    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub(crate) struct BatchCost {
        pub(crate) requests: u64,
        pub(crate) attributes: u64,
    }

    /// The attributes one request brought back, in the order `mask` names them.
    pub(crate) struct AttributeBatch<T> {
        pub(crate) mask: u32,
        pub(crate) values: T,
    }

    /// Reads the attributes `mask` names in a single request.
    pub(crate) fn copy(
        element: &AXElement,
        mask: u32,
        deadline: Deadline,
        cost: &mut BatchCost,
    ) -> Result<AttributeBatch<CFArray<CFType>>, i32> {
        without_children_on_failure(mask, |mask| {
            cost.requests += 1;
            cost.attributes += u64::from(mask.count_ones());
            copy_once(element, mask, deadline)
        })
    }

    /// Listing children is the one part of a batch that can cost an application
    /// real work. When the request that carries them fails, the attributes are
    /// asked for again on their own, so an element whose children take too long
    /// still says what it is. An element that is gone, or an API that is off,
    /// has nothing more to answer.
    pub(super) fn without_children_on_failure<T>(
        mask: u32,
        mut read: impl FnMut(u32) -> Result<T, i32>,
    ) -> Result<AttributeBatch<T>, i32> {
        let attributes_alone = mask & !attribute_bit(CHILDREN);
        let (mask, values) = match read(mask) {
            Ok(values) => (mask, values),
            Err(error)
                if attributes_alone != mask
                    && error != kAXErrorInvalidUIElement
                    && error != kAXErrorAPIDisabled =>
            {
                (attributes_alone, read(attributes_alone)?)
            }
            Err(error) => return Err(error),
        };
        Ok(AttributeBatch { mask, values })
    }

    fn copy_once(
        element: &AXElement,
        mask: u32,
        deadline: Deadline,
    ) -> Result<CFArray<CFType>, i32> {
        let (error, values) = copy_node_attribute_values(element, mask, deadline);
        let values = created_cf_array(values);
        if error != kAXErrorSuccess {
            return Err(error);
        }
        values
            .filter(|values| values.len() as u64 == u64::from(mask.count_ones()))
            .ok_or(kAXErrorFailure)
    }
}

pub(crate) use imp::{BatchCost, copy};

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::imp::without_children_on_failure;
    use crate::tree::properties::node_attribute_status::{CHILDREN, ROLE, TITLE, attribute_bit};
    use accessibility_sys::{
        kAXErrorAPIDisabled, kAXErrorCannotComplete, kAXErrorFailure, kAXErrorInvalidUIElement,
    };

    const ATTRIBUTES: u32 = attribute_bit(ROLE) | attribute_bit(TITLE);
    const WITH_CHILDREN: u32 = ATTRIBUTES | attribute_bit(CHILDREN);

    #[test]
    fn children_that_fail_the_request_leave_the_attributes_readable() {
        for error in [kAXErrorCannotComplete, kAXErrorFailure] {
            let mut asked = Vec::new();
            let batch = without_children_on_failure(WITH_CHILDREN, |mask| {
                asked.push(mask);
                if mask == WITH_CHILDREN {
                    Err(error)
                } else {
                    Ok("attributes")
                }
            })
            .unwrap();

            assert_eq!(asked, [WITH_CHILDREN, ATTRIBUTES]);
            assert_eq!((batch.mask, batch.values), (ATTRIBUTES, "attributes"));
        }
    }

    #[test]
    fn a_request_that_works_or_carries_no_children_is_made_once() {
        for (mask, answer) in [
            (WITH_CHILDREN, Ok(())),
            (ATTRIBUTES, Err(kAXErrorCannotComplete)),
        ] {
            let mut asked = 0;
            let batch = without_children_on_failure(mask, |_| {
                asked += 1;
                answer
            });

            assert_eq!(asked, 1);
            assert_eq!(
                batch.map(|batch| batch.mask).ok(),
                answer.ok().map(|_| mask)
            );
        }
    }

    #[test]
    fn an_element_that_is_gone_is_not_asked_twice() {
        for error in [kAXErrorInvalidUIElement, kAXErrorAPIDisabled] {
            let mut asked = 0;
            let batch = without_children_on_failure::<()>(WITH_CHILDREN, |_| {
                asked += 1;
                Err(error)
            });

            assert_eq!((asked, batch.err()), (1, Some(error)));
        }
    }
}
